//! Everything slow happens here, away from the thread that draws: icons, the wallpaper,
//! the list of apps and files, battery, Wi-Fi and volume.

use crate::{
    apps::{self, take, APPS_FOLDER},
    cx::PLATE_GAP,
    win::{wide, WM_WAKE},
};
use std::{
    path::{Path, PathBuf},
    sync::mpsc::*,
    time::Duration,
};
use taranga_paint::{Backdrop, Canvas, Color, Image, Rect};
use windows::{
    core::{Result, GUID, PCWSTR},
    Networking::Connectivity::{NetworkConnectivityLevel, NetworkInformation},
    Win32::{
        Foundation::*,
        Graphics::{Gdi::*, Imaging::*},
        Media::Audio::{Endpoints::IAudioEndpointVolume, *},
        System::{Com::*, Power::*},
        UI::{Shell::*, WindowsAndMessaging::*},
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

pub enum News {
    Icon(String, Option<Image>),
    Backdrop(Backdrop),
    Apps(Vec<Entry>),
    Files(Vec<Entry>),
    Status(Status),
}

pub enum Sound {
    Change(i32),
    ToggleMute,
    Set(u8),
}

/// Look of the glass for one screen.
#[derive(Clone, Copy)]
pub struct Glass {
    pub w: i32,
    pub h: i32,
    pub dark: bool,
}

pub struct Workers {
    pub news: Receiver<News>,
    icons: Sender<(String, i32, bool)>,
    index: Sender<bool>,
    wall: Sender<Glass>,
    sound: Sender<Sound>,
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
            icons: spawn(&post, |rx: Receiver<(String, i32, bool)>, post| {
                for (target, size, plate) in rx {
                    let img = icon(&target, size).map(|i| if plate { dress(i, size) } else { i });
                    post.send(News::Icon(target, img));
                }
            }),
            index: spawn(&post, |rx: Receiver<bool>, post| {
                for files in rx {
                    post.send(News::Apps(list_apps()));
                    if files {
                        post.send(News::Files(list_files()));
                    }
                }
            }),
            wall: spawn(&post, |rx: Receiver<Glass>, post| {
                for g in rx {
                    post.send(News::Backdrop(backdrop(g)));
                }
            }),
            sound: spawn(&post, watch),
        }
    }

    pub fn icon(&self, target: &str, size: i32, plate: bool) {
        let _ = self.icons.send((target.to_string(), size, plate));
    }
    pub fn index(&self, files: bool) {
        let _ = self.index.send(files);
    }
    pub fn backdrop(&self, g: Glass) {
        let _ = self.wall.send(g);
    }
    pub fn sound(&self, s: Sound) {
        let _ = self.sound.send(s);
    }
}

// ---- icons

fn icon(target: &str, size: i32) -> Option<Image> {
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

/// Put an icon on a white plate with round corners, so that the dock looks of one piece.
/// Icons that already are such a tile stay as they are.
fn dress(icon: Image, size: i32) -> Image {
    if icon.filled() > 0.86 {
        return icon;
    }
    let s = size as f32;
    let mut px = vec![0; (size * size) as usize];
    let mut c = Canvas::new(&mut px, size, size);
    let r = Rect::new(0.0, 0.0, s, s).grow(-s * PLATE_GAP);
    c.shadow(r, r.w * 0.235, s * 0.04, s * 0.012, Color::BLACK.alpha(0.3));
    c.gradient(r, r.w * 0.235, Color::rgb(0xffffff), Color::rgb(0xe4e7ee));
    c.image(&icon, r.grow(-r.w * 0.11), 1.0);
    c.rim(r, r.w * 0.235, 1.0f32.max(s / 128.0), Color::WHITE, Color::BLACK.alpha(0.1));
    Image::new(size, size, px)
}

// ---- wallpaper

fn backdrop(g: Glass) -> Backdrop {
    let tint = if g.dark { Color::rgb(0x14151a).alpha(0.26) } else { Color::rgb(0xf6f6f8).alpha(0.4) };
    match wallpaper(g.w, g.h) {
        Ok((w, h, px)) => Backdrop::new(w, h, px, (g.w, g.h), tint, 1.6, g.dark),
        Err(_) => {
            let bgr = unsafe { GetSysColor(COLOR_BACKGROUND) };
            let c = Color { r: bgr as u8, g: (bgr >> 8) as u8, b: (bgr >> 16) as u8, a: 255 };
            Backdrop::plain(c.mix(Color { a: 255, ..tint }, tint.a as f32 / 255.0).legible(g.dark))
        }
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
        let w = 160i32;
        let h = (w * sh / sw.max(1)).clamp(1, 640);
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
    let mut last = None;
    loop {
        let now = status();
        if last != Some(now) {
            last = Some(now);
            post.send(News::Status(now));
        }
        match rx.recv_timeout(Duration::from_secs(2)) {
            Ok(first) => {
                // A dragged slider sends many; only the end of the queue counts for `Set`.
                let mut all: Vec<Sound> = std::iter::once(first).chain(rx.try_iter()).collect();
                let last = all.iter().rposition(|s| matches!(s, Sound::Set(_))).unwrap_or(0);
                all.drain(..last);
                all.into_iter().for_each(|s| drop(apply(s)));
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

fn output() -> Result<IAudioEndpointVolume> {
    unsafe {
        let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        all.GetDefaultAudioEndpoint(eRender, eMultimedia)?.Activate(CLSCTX_ALL, None)
    }
}

fn apply(s: Sound) -> Result<()> {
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
