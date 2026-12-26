//! Everything slow happens here, away from the thread that draws: icons, the wallpaper,
//! the list of apps and files, battery, Wi-Fi and volume.

use crate::{
    apps::{self, take, APPS_FOLDER},
    update::{self, Found},
    wifi,
    win::{wide, WM_WAKE},
};
use flow_paint::{Backdrop, Color, Image};
use std::{
    cell::Cell,
    path::{Path, PathBuf},
    sync::mpsc::*,
    time::Duration,
};
use windows::{
    core::{w, Result, GUID, PCWSTR},
    Media::Control::{
        GlobalSystemMediaTransportControlsSession as Session,
        GlobalSystemMediaTransportControlsSessionManager as Manager,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus as PlaybackStatus,
    },
    Networking::Connectivity::{NetworkConnectivityLevel, NetworkInformation},
    Win32::{
        Foundation::*,
        Graphics::{Gdi::*, Imaging::*},
        Media::Audio::{Endpoints::IAudioEndpointVolume, *},
        Storage::FileSystem::*,
        System::{Com::*, Power::*, IO::DeviceIoControl},
        UI::{
            Shell::{Common::COMDLG_FILTERSPEC, *},
            WindowsAndMessaging::*,
        },
    },
};

#[derive(Clone, Debug)]
pub struct Entry {
    pub name: String,
    pub target: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Status {
    /// Percent; None on a computer without a battery.
    pub battery: Option<u8>,
    pub charging: bool,
    pub net: Net,
    /// Percent; None without a sound output.
    pub volume: Option<u8>,
    pub muted: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Net {
    #[default]
    None,
    Cable,
    /// 0 to 5 bars.
    Wifi(u8),
}

/// What is playing, as told by the player itself.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Media {
    pub there: bool,
    pub playing: bool,
    pub title: String,
    pub artist: String,
}

/// The wallpaper as seen through each kind of glass.
pub struct Glasses {
    /// The dock: clear.
    pub clear: Backdrop,
    /// The control centre: clear, but never too bright for white text.
    pub dim: Backdrop,
    /// Menus and search: nearly opaque.
    pub thick: Backdrop,
    /// The top of the screen is so light that text on it must be dark.
    pub light_top: bool,
}

pub enum News {
    /// The newest files in Downloads.
    Downloads(Vec<Entry>),
    /// What was opened last, newest first.
    Recent(Vec<Entry>),
    /// This version is in place and runs from the next start on.
    Updated(String, bool),
    /// There is none, or (false) nobody could be asked.
    NoUpdate(bool),
    Networks(wifi::Found),
    /// A picture was picked for the corner of the bar.
    Mark(String),
    /// The window in front was maximised, or stopped being so.
    Maximised,
    Icon(String, Option<Image>),
    Glass(Box<Glasses>),
    Detail(Media, Option<u8>),
    Playing(Media),
    Apps(Vec<Entry>),
    Files(Vec<Entry>),
    Status(Status),
}

pub enum Sound {
    Change(i32),
    ToggleMute,
    Set(u8),
    /// Brightness of the built-in screen, percent.
    Display(u8),
    /// Go back (-1), play or pause (0), or go on (1).
    Player(i32),
    /// Start or stop looking at what plays and how bright the screen is.
    Detail(bool),
    /// Whether to tell all the time what plays.
    Live(bool),
}

/// Look of the glass for one screen.
#[derive(Clone, Copy)]
pub struct Glass {
    pub w: i32,
    pub h: i32,
    pub dark: bool,
    /// 0 is clear, 1 is tinted.
    pub tint: f32,
}

pub struct Workers {
    pub news: Receiver<News>,
    icons: [Sender<(String, i32)>; 3],
    /// Which of them is asked next.
    turn: Cell<usize>,
    index: Sender<bool>,
    /// True for the downloads, false for what was opened last.
    newest: Sender<bool>,
    wall: Sender<Glass>,
    sound: Sender<Sound>,
    wifi: Sender<Option<String>>,
    /// True when the user asked, and wants an answer.
    update: Sender<bool>,
    post: Post,
}

/// Sends news and wakes the main loop.
#[derive(Clone)]
struct Post(Sender<News>, isize);

impl Post {
    fn send(&self, n: News) {
        if self.0.send(n).is_ok() {
            unsafe {
                let _ = PostMessageW(Some(HWND(self.1 as *mut _)), WM_WAKE, WPARAM(0), LPARAM(0));
            }
        }
    }
}

fn spawn<T: Send + 'static>(post: &Post, f: impl FnOnce(Receiver<T>, Post) + Send + 'static) -> Sender<T> {
    let (tx, rx) = channel();
    let post = post.clone();
    std::thread::spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
        }
        f(rx, post);
    });
    tx
}

impl Workers {
    pub fn start(wake: HWND) -> Self {
        let (tx, news) = channel();
        let post = Post(tx, wake.0 as isize);
        Self {
            news,
            // Windows takes its time for each, and the grid of all apps asks for many.
            icons: std::array::from_fn(|_| {
                spawn(&post, |rx: Receiver<(String, i32)>, post| {
                    for (target, size) in rx {
                        let img = icon(&target, size);
                        post.send(News::Icon(target, img));
                    }
                })
            }),
            turn: Cell::new(0),
            index: spawn(&post, |rx: Receiver<bool>, post| {
                for files in rx {
                    post.send(News::Apps(list_apps()));
                    if files {
                        post.send(News::Files(list_files()));
                    }
                }
            }),
            newest: spawn(&post, |rx: Receiver<bool>, post| {
                for downloads in rx {
                    post.send(if downloads {
                        News::Downloads(downloads_now())
                    } else {
                        News::Recent(recent())
                    });
                }
            }),
            wall: spawn(&post, |rx: Receiver<Glass>, post| {
                for g in rx {
                    post.send(News::Glass(Box::new(glasses(g))));
                }
            }),
            sound: spawn(&post, watch),
            wifi: spawn(&post, |rx: Receiver<Option<String>>, post| {
                for join in rx {
                    if let Some(profile) = join {
                        wifi::join(&profile);
                        continue;
                    }
                    // What Windows knows already, then what a fresh look finds.
                    post.send(News::Networks(wifi::list()));
                    wifi::scan();
                    std::thread::sleep(Duration::from_millis(2500));
                    post.send(News::Networks(wifi::list()));
                }
            }),
            update: spawn(&post, |rx: Receiver<bool>, post| {
                for asked in rx {
                    match update::fetch() {
                        Found::New(version) => post.send(News::Updated(version, asked)),
                        Found::Nothing if asked => post.send(News::NoUpdate(true)),
                        Found::Failed if asked => post.send(News::NoUpdate(false)),
                        _ => {}
                    }
                }
            }),
            post: post.clone(),
        }
    }

    pub fn icon(&self, target: &str, size: i32) {
        let turn = self.turn.replace(self.turn.get() + 1);
        let _ = self.icons[turn % self.icons.len()].send((target.to_string(), size));
    }
    pub fn index(&self, files: bool) {
        let _ = self.index.send(files);
    }
    pub fn backdrop(&self, g: Glass) {
        let _ = self.wall.send(g);
    }
    pub fn newest(&self, downloads: bool) {
        let _ = self.newest.send(downloads);
    }
    pub fn update(&self, asked: bool) {
        let _ = self.update.send(asked);
    }
    pub fn networks(&self) {
        let _ = self.wifi.send(None);
    }
    pub fn join(&self, profile: &str) {
        let _ = self.wifi.send(Some(profile.to_string()));
    }

    /// Let the person pick a picture for the corner of the bar.
    pub fn choose_mark(&self) {
        let post = self.post.clone();
        std::thread::spawn(move || unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
            let ask = || -> Result<Option<String>> {
                let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
                d.SetTitle(w!("Choose a picture for the menu bar"))?;
                d.SetFileTypes(&[COMDLG_FILTERSPEC {
                    pszName: w!("Pictures"),
                    pszSpec: w!("*.png;*.ico;*.jpg;*.jpeg;*.bmp;*.gif"),
                }])?;
                d.Show(None)?;
                Ok(take(d.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?))
            };
            if let Ok(Some(path)) = ask() {
                post.send(News::Mark(path));
            }
        });
    }

    pub fn sound(&self, s: Sound) {
        let _ = self.sound.send(s);
    }
}

// ---- icons

/// Icons asked for under this prefix are pictures from a file.
pub const PICTURE: &str = "picture:";

fn icon(target: &str, size: i32) -> Option<Image> {
    if let Some(path) = target.strip_prefix(PICTURE) {
        return picture(path, 128).ok();
    }
    let target = &apps::icon_source(target);
    shell_icon(target, size).ok().or_else(|| file_icon(&apps::resolve(target), size))
}

fn shell_icon(target: &str, size: i32) -> Result<Image> {
    unsafe {
        let name = wide(target);
        let item: IShellItemImageFactory = SHCreateItemFromParsingName(PCWSTR(name.as_ptr()), None)?;
        let want = SIZE { cx: size, cy: size };
        let bitmap = item.GetImage(want, SIIGBF_ICONONLY | SIIGBF_BIGGERSIZEOK)?;
        let image = from_bitmap(bitmap);
        let _ = DeleteObject(bitmap.into());
        image.ok_or_else(|| windows::core::Error::from(E_FAIL))
    }
}

/// The old way, for files the shell cannot picture.
fn file_icon(path: &str, size: i32) -> Option<Image> {
    unsafe {
        let mut name = [0u16; 260];
        for (d, s) in name.iter_mut().zip(path.encode_utf16().take(259)) {
            *d = s;
        }
        let mut icons = [HICON::default()];
        let n = PrivateExtractIconsW(&name, 0, size, size, Some(&mut icons), None, 0);
        if n == 0 || n == u32::MAX || icons[0].is_invalid() {
            return None;
        }
        let mut info = ICONINFO::default();
        let got = GetIconInfo(icons[0], &mut info);
        let image = got.is_ok().then(|| from_bitmap(info.hbmColor)).flatten();
        let _ = DeleteObject(info.hbmColor.into());
        let _ = DeleteObject(info.hbmMask.into());
        let _ = DestroyIcon(icons[0]);
        image
    }
}

fn from_bitmap(bitmap: HBITMAP) -> Option<Image> {
    unsafe {
        let mut b = BITMAP::default();
        let size = size_of::<BITMAP>() as i32;
        if GetObjectW(bitmap.into(), size, Some((&raw mut b).cast())) == 0 {
            return None;
        }
        let (w, h) = (b.bmWidth, b.bmHeight.abs());
        if !(1..=1024).contains(&w) || !(1..=1024).contains(&h) {
            return None;
        }
        let mut info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut px = vec![0u32; (w * h) as usize];
        let dc = CreateCompatibleDC(None);
        let bits = Some(px.as_mut_ptr().cast());
        let rows = GetDIBits(dc, bitmap, 0, h as u32, bits, &mut info, DIB_RGB_COLORS);
        let _ = DeleteDC(dc);
        // An empty picture is as good as none; the caller then tries another way.
        if rows == 0 || px.iter().all(|p| *p == 0) {
            return None;
        }
        Image::repair(&mut px);
        Some(trim(w, h, px))
    }
}

/// Cut off wide empty borders, so that all icons on the dock look equally big.
fn trim(w: i32, h: i32, px: Vec<u32>) -> Image {
    let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
    for y in 0..h {
        for x in 0..w {
            if px[(y * w + x) as usize] >> 24 > 8 {
                (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x + 1), y1.max(y + 1));
            }
        }
    }
    let side = (x1 - x0).max(y1 - y0);
    if side < 8 || side * 10 > w.min(h) * 9 {
        return Image::new(w, h, px);
    }
    let (ox, oy) = ((x0 + x1 - side) / 2, (y0 + y1 - side) / 2);
    let mut cut = Vec::with_capacity((side * side) as usize);
    for y in oy..oy + side {
        for x in ox..ox + side {
            let inside = (0..w).contains(&x) && (0..h).contains(&y);
            cut.push(if inside { px[(y * w + x) as usize] } else { 0 });
        }
    }
    Image::new(side, side, cut)
}

/// A picture file, made to fit a square.
fn picture(path: &str, side: i32) -> Result<Image> {
    unsafe {
        let f: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let path = wide(path);
        let how = WICDecodeMetadataCacheOnDemand;
        let file = f.CreateDecoderFromFilename(PCWSTR(path.as_ptr()), None, GENERIC_READ, how)?;
        let frame = file.GetFrame(0)?;
        let (mut iw, mut ih) = (0, 0);
        frame.GetSize(&mut iw, &mut ih)?;
        let fit = side as f32 / iw.max(ih).max(1) as f32;
        let w = ((iw as f32 * fit) as i32).clamp(1, side);
        let h = ((ih as f32 * fit) as i32).clamp(1, side);
        let conv = f.CreateFormatConverter()?;
        let format = &GUID_WICPixelFormat32bppPBGRA as *const GUID;
        let palette = WICBitmapPaletteTypeCustom;
        conv.Initialize(&frame, format, WICBitmapDitherTypeNone, None, 0.0, palette)?;
        let scaler = f.CreateBitmapScaler()?;
        scaler.Initialize(&conv, w as u32, h as u32, WICBitmapInterpolationModeFant)?;
        let mut bytes = vec![0u8; (w * h * 4) as usize];
        scaler.CopyPixels(std::ptr::null(), w as u32 * 4, &mut bytes)?;
        let mut px = vec![0u32; (side * side) as usize];
        let (ox, oy) = ((side - w) / 2, (side - h) / 2);
        for (i, b) in bytes.chunks_exact(4).enumerate() {
            let (x, y) = (i as i32 % w + ox, i as i32 / w + oy);
            px[(y * side + x) as usize] = u32::from_le_bytes([b[0], b[1], b[2], b[3]]);
        }
        Ok(Image::new(side, side, px))
    }
}

// ---- wallpaper

pub fn glasses(g: Glass) -> Glasses {
    let (w, h, mut px) = wallpaper(g.w, g.h).unwrap_or_else(|_| {
        let bgr = unsafe { GetSysColor(COLOR_BACKGROUND) };
        (1, 1, vec![(bgr & 255) << 16 | bgr & 0xff00 | bgr >> 16 & 255])
    });
    let strip = &px[..(w * (h / 24).max(1)) as usize];
    let light = strip.iter().map(|p| Color::rgb(p & 0xff_ffff).luma()).sum::<f32>() / strip.len() as f32;
    Backdrop::soften(&mut px, w, h);
    let make = |look: &dyn Fn(Color) -> Color| Backdrop::new(w, h, &px, (g.w, g.h), look);
    let night = Color::rgb(0x1c1d22);
    // 0.5 is how macOS comes.
    let tint = |clear: f32, usual: f32, tinted: f32| {
        let t = g.tint.clamp(0.0, 1.0) * 2.0;
        if t < 1.0 {
            clear + (usual - clear) * t
        } else {
            usual + (tinted - usual) * (t - 1.0)
        }
    };
    let dim = if g.dark { tint(0.16, 0.3, 0.66) } else { tint(0.04, 0.12, 0.5) };
    let (thick, most) = (tint(0.36, 0.58, 0.94), tint(96.0, 78.0, 60.0));
    let (white, least) = (tint(0.5, 0.7, 0.96), tint(184.0, 200.0, 226.0));
    Glasses {
        clear: make(&|c| {
            let c = c.vivid(1.3);
            if g.dark {
                c.mix(Color::BLACK, 0.24)
            } else {
                c.mix(Color::WHITE, 0.2)
            }
        }),
        dim: make(&|c| c.vivid(1.35).mix(Color::BLACK, dim).at_most(118.0)),
        thick: make(&|c| {
            let c = c.vivid(1.5);
            if g.dark {
                c.mix(night, thick).at_most(most)
            } else {
                c.mix(Color::WHITE, white).at_least(least)
            }
        }),
        light_top: light > 158.0,
    }
}

/// A small copy of the wallpaper, cut to the shape of the screen like "Fill" does.
fn wallpaper(sw: i32, sh: i32) -> Result<(i32, i32, Vec<u32>)> {
    unsafe {
        let mut path = [0u16; 1024];
        SystemParametersInfoW(
            SPI_GETDESKWALLPAPER,
            path.len() as u32,
            Some(path.as_mut_ptr().cast()),
            Default::default(),
        )?;
        let f: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let file = f.CreateDecoderFromFilename(
            PCWSTR(path.as_ptr()),
            None,
            GENERIC_READ,
            WICDecodeMetadataCacheOnDemand,
        )?;
        let frame = file.GetFrame(0)?;
        let (mut iw, mut ih) = (0, 0);
        frame.GetSize(&mut iw, &mut ih)?;
        let w = 320i32;
        let h = (w * sh / sw.max(1)).clamp(1, 1280);
        let fit = (w as f32 / iw as f32).max(h as f32 / ih as f32);
        let bw = ((iw as f32 * fit).round() as i32).clamp(w, 4096);
        let bh = ((ih as f32 * fit).round() as i32).clamp(h, 4096);
        let scaler = f.CreateBitmapScaler()?;
        scaler.Initialize(&frame, bw as u32, bh as u32, WICBitmapInterpolationModeFant)?;
        let conv = f.CreateFormatConverter()?;
        conv.Initialize(
            &scaler,
            &GUID_WICPixelFormat32bppBGRA as *const GUID,
            WICBitmapDitherTypeNone,
            None,
            0.0,
            WICBitmapPaletteTypeCustom,
        )?;
        let cut = WICRect { X: (bw - w) / 2, Y: (bh - h) / 2, Width: w, Height: h };
        let mut bytes = vec![0u8; (w * h * 4) as usize];
        conv.CopyPixels(&cut, w as u32 * 4, &mut bytes)?;
        let px = bytes.chunks_exact(4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], 255])).collect();
        Ok((w, h, px))
    }
}

// ---- things to search

fn list_apps() -> Vec<Entry> {
    let mut all = apps_folder().unwrap_or_default();
    if all.is_empty() {
        for var in ["ProgramData", "APPDATA"] {
            if let Some(d) = std::env::var_os(var) {
                let dir = PathBuf::from(d).join(r"Microsoft\Windows\Start Menu\Programs");
                walk(&dir, 6, &mut all, &|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk")));
            }
        }
        for e in &mut all {
            e.name = e.name.trim_end_matches(".lnk").to_string();
        }
    }
    all.sort_by(|a, b| a.name.cmp(&b.name));
    all.dedup_by(|a, b| a.name == b.name);
    all
}

/// Everything the Start menu knows, Store apps included.
fn apps_folder() -> Result<Vec<Entry>> {
    unsafe {
        let folder: IShellItem = SHGetKnownFolderItem(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None)?;
        let items: IEnumShellItems = folder.BindToHandler(None, &BHID_EnumItems)?;
        let mut out = Vec::new();
        loop {
            let mut next = [None];
            let mut n = 0;
            if items.Next(&mut next, Some(&mut n)).is_err() || n == 0 {
                return Ok(out);
            }
            let Some(item) = next[0].take() else { return Ok(out) };
            let text = |how| item.GetDisplayName(how).ok().and_then(take);
            let (Some(name), Some(id)) = (text(SIGDN_NORMALDISPLAY), text(SIGDN_PARENTRELATIVEPARSING))
            else {
                continue;
            };
            out.push(Entry { name, target: APPS_FOLDER.to_string() + &id });
        }
    }
}

fn list_files() -> Vec<Entry> {
    let mut all = Vec::new();
    for id in [FOLDERID_Desktop, FOLDERID_Documents, FOLDERID_Downloads] {
        // Asked from Windows, because OneDrive likes to move these.
        let dir = unsafe { SHGetKnownFolderPath(&id, KF_FLAG_DEFAULT, None) };
        if let Some(dir) = dir.ok().and_then(take) {
            walk(Path::new(&dir), 5, &mut all, &|_| true);
        }
    }
    all
}

/// What lies directly in this folder of Windows, the newest first.
fn newest_in(folder: &windows::core::GUID, most: usize, want: &dyn Fn(&Path) -> bool) -> Vec<Entry> {
    let dir = unsafe { SHGetKnownFolderPath(folder, KF_FLAG_DEFAULT, None) };
    let Some(dir) = dir.ok().and_then(take) else { return Vec::new() };
    let mut all = Vec::new();
    walk(Path::new(&dir), 0, &mut all, want);
    let age = |e: &Entry| std::fs::metadata(&e.target).and_then(|m| m.modified()).ok();
    all.sort_by_cached_key(|e| std::cmp::Reverse(age(e)));
    all.truncate(most);
    all
}

fn downloads_now() -> Vec<Entry> {
    newest_in(&FOLDERID_Downloads, 12, &|_| true)
}

/// Windows keeps a link to each file one opens.
fn recent() -> Vec<Entry> {
    let link = |p: &Path| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk"));
    let mut all = newest_in(&FOLDERID_Recent, 12, &link);
    all.iter_mut().for_each(|e| e.name = e.name.trim_end_matches(".lnk").to_string());
    all
}

const MOST: usize = 30_000;

/// Names only; no file is ever opened. Skips hidden, linked and generated folders.
fn walk(dir: &Path, depth: u32, out: &mut Vec<Entry>, want: &dyn Fn(&Path) -> bool) {
    use std::os::windows::fs::MetadataExt;
    const HIDDEN_SYSTEM: u32 = 0x2 | 0x4;
    let Ok(items) = std::fs::read_dir(dir) else { return };
    for item in items.flatten() {
        if out.len() >= MOST {
            return;
        }
        let name = item.file_name().to_string_lossy().into_owned();
        let Ok(meta) = item.metadata() else { continue };
        if name.starts_with('.') || meta.file_attributes() & HIDDEN_SYSTEM != 0 {
            continue;
        }
        let path = item.path();
        if want(&path) {
            out.push(Entry { name: name.clone(), target: path.to_string_lossy().into_owned() });
        }
        let noise = matches!(name.as_str(), "node_modules" | "target" | "__pycache__" | "venv");
        if depth > 0 && meta.is_dir() && !meta.file_type().is_symlink() && !noise {
            walk(&path, depth - 1, out, want);
        }
    }
}

// ---- battery, network, sound

fn watch(rx: Receiver<Sound>, post: Post) {
    let (mut last, mut detail, mut told, mut big) = (None, false, None, None);
    let (mut live, mut playing) = (false, Media::default());
    loop {
        // Windows tells of this by itself, but an event can be missed.
        let front = unsafe { GetForegroundWindow() };
        let now = (front.0 as isize, unsafe { IsZoomed(front) }.as_bool());
        if big.replace(now).is_some_and(|was| was != now) {
            post.send(News::Maximised);
        }
        let now = status();
        if last != Some(now) {
            last = Some(now);
            post.send(News::Status(now));
        }
        let plays = if detail || live { media().unwrap_or_default() } else { Media::default() };
        if plays != playing {
            playing = plays.clone();
            post.send(News::Playing(plays.clone()));
        }
        if detail {
            let now = (plays, brightness());
            if told.as_ref() != Some(&now) {
                told = Some(now.clone());
                post.send(News::Detail(now.0, now.1));
            }
        }
        // The panel is open: look more often, for the title of the next song.
        match rx.recv_timeout(Duration::from_millis(if detail { 1000 } else { 2000 })) {
            Ok(first) => {
                // A dragged slider sends many; only the end of the queue counts for `Set`.
                let mut all: Vec<Sound> = std::iter::once(first).chain(rx.try_iter()).collect();
                let last = all.iter().rposition(|s| matches!(s, Sound::Set(_) | Sound::Display(_)));
                all.drain(..last.unwrap_or(0));
                for s in all {
                    match s {
                        Sound::Detail(on) => (detail, told) = (on, None),
                        Sound::Live(on) => live = on,
                        s => drop(apply(s)),
                    }
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

fn player() -> Result<Session> {
    // Asked every other second, so its manager is kept.
    thread_local!(static MANAGER: std::cell::RefCell<Option<Manager>> = const { std::cell::RefCell::new(None) });
    MANAGER.with_borrow_mut(|m| {
        if m.is_none() {
            *m = Some(Manager::RequestAsync()?.join()?);
        }
        m.as_ref().ok_or_else(windows::core::Error::empty)?.GetCurrentSession()
    })
}

fn media() -> Result<Media> {
    let s = player()?;
    let what = s.TryGetMediaPropertiesAsync()?.join()?;
    Ok(Media {
        there: true,
        playing: s.GetPlaybackInfo()?.PlaybackStatus()? == PlaybackStatus::Playing,
        title: what.Title()?.to_string(),
        artist: what.Artist()?.to_string(),
    })
}

/// Talk to the driver of a laptop's own screen. External screens have none.
fn lcd(code: u32, send: &[u8], get: &mut [u8]) -> Result<u32> {
    unsafe {
        let share = FILE_SHARE_READ | FILE_SHARE_WRITE;
        let h = CreateFileW(w!(r"\\.\LCD"), 0, share, None, OPEN_EXISTING, Default::default(), None)?;
        let mut n = 0;
        let done = DeviceIoControl(
            h,
            code,
            (!send.is_empty()).then_some(send.as_ptr().cast()),
            send.len() as u32,
            (!get.is_empty()).then_some(get.as_mut_ptr().cast()),
            get.len() as u32,
            Some(&mut n),
            None,
        );
        let _ = CloseHandle(h);
        done.map(|_| n)
    }
}

fn brightness() -> Option<u8> {
    // Which supply it is for, then the level on mains and on battery.
    let mut b = [0u8; 3];
    (lcd(0x230498, &[], &mut b).ok()? >= 3).then(|| if b[0] == 2 { b[2] } else { b[1] }.min(100))
}

fn output() -> Result<IAudioEndpointVolume> {
    unsafe {
        let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        all.GetDefaultAudioEndpoint(eRender, eMultimedia)?.Activate(CLSCTX_ALL, None)
    }
}

fn apply(s: Sound) -> Result<()> {
    match s {
        // 3: for mains and battery alike. Never quite dark.
        Sound::Display(v) => return lcd(0x23049C, &[3, v.clamp(5, 100), v.clamp(5, 100)], &mut []).map(drop),
        Sound::Player(turn) => {
            let p = player()?;
            let done = match turn {
                0 => p.TryTogglePlayPauseAsync()?,
                1 => p.TrySkipNextAsync()?,
                _ => p.TrySkipPreviousAsync()?,
            };
            return done.join().map(drop);
        }
        Sound::Detail(_) | Sound::Live(_) => return Ok(()),
        _ => {}
    }
    unsafe {
        let v = output()?;
        match s {
            Sound::Change(by) => {
                let now = v.GetMasterVolumeLevelScalar()? + by as f32 / 100.0;
                v.SetMasterVolumeLevelScalar(now.clamp(0.0, 1.0), std::ptr::null())?;
                v.SetMute(false, std::ptr::null())
            }
            Sound::Set(to) => {
                v.SetMasterVolumeLevelScalar(to.min(100) as f32 / 100.0, std::ptr::null())?;
                v.SetMute(false, std::ptr::null())
            }
            Sound::ToggleMute => v.SetMute(!v.GetMute()?.as_bool(), std::ptr::null()),
            _ => Ok(()),
        }
    }
}

fn status() -> Status {
    let mut s = Status::default();
    unsafe {
        let mut p = SYSTEM_POWER_STATUS::default();
        if GetSystemPowerStatus(&mut p).is_ok() {
            // Flag 128: no battery. 255: unknown.
            if p.BatteryFlag & 128 == 0 && p.BatteryLifePercent <= 100 {
                s.battery = Some(p.BatteryLifePercent);
            }
            s.charging = p.ACLineStatus == 1;
        }
        if let Ok(v) = output() {
            s.volume = v.GetMasterVolumeLevelScalar().ok().map(|v| (v * 100.0).round() as u8);
            s.muted = v.GetMute().is_ok_and(|m| m.as_bool());
        }
    }
    s.net = network().unwrap_or_default();
    s
}

/// Asked this way because the Wi-Fi API itself needs location permission on Windows 11.
fn network() -> Result<Net> {
    let p = NetworkInformation::GetInternetConnectionProfile()?;
    if p.GetNetworkConnectivityLevel()? == NetworkConnectivityLevel::None {
        return Ok(Net::None);
    }
    if !p.IsWlanConnectionProfile()? {
        return Ok(Net::Cable);
    }
    Ok(Net::Wifi(p.GetSignalBars().and_then(|b| b.Value()).unwrap_or(5).min(5)))
}
