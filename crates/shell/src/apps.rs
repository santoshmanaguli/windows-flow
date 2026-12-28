//! Which programs have windows, and how to start, show and close them.

use crate::win::{from_wide, wide};
use std::{cell::RefCell, collections::HashMap, path::Path};
use windows::{
    core::{w, Interface, BOOL, PCWSTR, PWSTR},
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        Storage::{EnhancedStorage::*, FileSystem::*, Packaging::Appx::*},
        System::{Com::*, Threading::*},
        UI::{
            Shell::{PropertiesSystem::*, *},
            WindowsAndMessaging::*,
        },
    },
};

pub const APPS_FOLDER: &str = "shell:AppsFolder\\";
pub const DOWNLOADS: &str = "shell:Downloads";
pub const RECYCLE_BIN: &str = "::{645FF040-5081-101B-9F08-00AA002F954E}";

/// One program with windows open.
#[derive(Clone, Debug)]
pub struct Running {
    /// Same for all windows of a program; lower case.
    pub key: String,
    /// What to open to start it.
    pub target: String,
    pub windows: Vec<HWND>,
}

unsafe extern "system" fn collect(h: HWND, lp: LPARAM) -> BOOL {
    (*(lp.0 as *mut Vec<HWND>)).push(h);
    true.into()
}

/// Would Alt+Tab show this window?
/// Programs made with Chromium (Chrome, Edge, VS Code and many more) paint in a window inside
/// their window, always at its top left. When the space at the edge of the screen changes at
/// the wrong moment, that inner window can be left a menu bar's height too high, with the
/// tabs off the screen, and nothing brings it back. So put it where it belongs.
pub fn mend(h: HWND) {
    unsafe {
        if IsIconic(h).as_bool() {
            return;
        }
        let mut last = None;
        while let Ok(inner) = FindWindowExW(Some(h), last, w!("Intermediate D3D Window"), None) {
            last = Some(inner);
            let (mut r, mut o) = (RECT::default(), POINT::default());
            let known = GetWindowRect(inner, &mut r).is_ok() && ClientToScreen(h, &mut o).as_bool();
            if known && (r.left, r.top) != (o.x, o.y) {
                let same = SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS;
                let _ = SetWindowPos(inner, None, 0, 0, 0, 0, same);
            }
        }
    }
}

/// Is this the desktop itself, with its icons?
pub fn is_desktop(h: HWND) -> bool {
    let mut name = [0u16; 16];
    let n = unsafe { GetClassNameW(h, &mut name) };
    matches!(from_wide(&name[..n.max(0) as usize]).as_str(), "Progman" | "WorkerW")
}

pub fn is_app_window(h: HWND) -> bool {
    unsafe {
        if !IsWindowVisible(h).as_bool() || GetWindowTextLengthW(h) == 0 {
            return false;
        }
        let style = GetWindowLongPtrW(h, GWL_EXSTYLE) as u32;
        let on_bar = style & WS_EX_APPWINDOW.0 != 0;
        let owned = GetWindow(h, GW_OWNER).is_ok_and(|o| !o.is_invalid());
        if !on_bar && (owned || style & (WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0) != 0) {
            return false;
        }
        // Store apps leave invisible windows around; "cloaked" also means another desktop.
        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, (&raw mut cloaked).cast(), 4);
        cloaked == 0
    }
}

/// All windows of programs that can be seen, from the front to the back.
pub fn shown() -> Vec<HWND> {
    let mut all: Vec<HWND> = Vec::with_capacity(256);
    unsafe {
        let _ = EnumWindows(Some(collect), LPARAM(&raw mut all as isize));
        all.retain(|h| !IsIconic(*h).as_bool() && is_app_window(*h));
    }
    all
}

/// All programs with windows, front window first.
pub fn running() -> Vec<Running> {
    gather(|_| None)
}

/// The same for Alt+Tab, where two users of a browser are two programs, and so is a web page
/// installed as a program.
pub fn users() -> Vec<Running> {
    gather(|h| Badge::of(h).map(|b| b.id))
}

/// What a window says about itself for the taskbar, where that is more than its program.
pub struct Badge {
    pub id: String,
    pub name: String,
    /// An icon file.
    pub icon: Option<String>,
}

impl Badge {
    pub fn of(h: HWND) -> Option<Self> {
        unsafe {
            let store: IPropertyStore = SHGetPropertyStoreForWindow(h).ok()?;
            let get = |key: &PROPERTYKEY| store.GetValue(key).map(|v| v.to_string()).unwrap_or_default();
            let id = get(&PKEY_AppUserModel_ID);
            let icon = get(&PKEY_AppUserModel_RelaunchIconResource);
            // "C:\\path\\file.ico,0"
            let icon =
                icon.rsplit_once(',').map_or(icon.as_str(), |(file, _)| file).trim_matches('"').to_string();
            let name = get(&PKEY_AppUserModel_RelaunchDisplayNameResource);
            (!id.is_empty()).then(|| Self {
                id,
                // A text inside a file, which we do not look up.
                name: if name.starts_with('@') { String::new() } else { name },
                icon: (icon.to_lowercase().ends_with(".ico") && Path::new(&icon).is_file()).then_some(icon),
            })
        }
    }
}

fn gather(id: impl Fn(HWND) -> Option<String>) -> Vec<Running> {
    let mut all: Vec<HWND> = Vec::with_capacity(256);
    unsafe {
        let _ = EnumWindows(Some(collect), LPARAM(&raw mut all as isize));
    }
    let mut out: Vec<Running> = Vec::new();
    KNOWN.with_borrow_mut(|k| k.retain(|h, _| all.contains(&HWND(*h as *mut _))));
    for h in all.into_iter().filter(|h| is_app_window(*h)) {
        let Some(target) = target_of(h) else { continue };
        let mut key = target.to_lowercase();
        if let Some(id) = id(h) {
            key = key + "|" + &id;
        }
        match out.iter_mut().find(|r| r.key == key) {
            Some(r) => r.windows.push(h),
            None => out.push(Running { key, target, windows: vec![h] }),
        }
    }
    out
}

thread_local! {
    /// Which program a window belongs to never changes, and asking costs a process handle
    /// or, for Store apps, a question to Explorer. The process number is kept as well,
    /// because Windows gives the number of a closed window to a new one some day.
    static KNOWN: RefCell<HashMap<isize, (u32, String)>> = RefCell::default();
}

/// What to open to get the program of this window: an .exe path or an entry of the
/// apps folder.
pub fn target_of(h: HWND) -> Option<String> {
    let mut pid = 0;
    unsafe {
        GetWindowThreadProcessId(h, Some(&mut pid));
    }
    if pid == std::process::id() {
        return None;
    }
    let key = h.0 as isize;
    let known = KNOWN.with_borrow(|k| k.get(&key).filter(|(p, _)| *p == pid).map(|(_, t)| t.clone()));
    known.or_else(|| {
        let target = ask_target(h, pid)?;
        KNOWN.with_borrow_mut(|k| k.insert(key, (pid, target.clone())));
        Some(target)
    })
}

fn ask_target(h: HWND, pid: u32) -> Option<String> {
    unsafe {
        let mut class = [0u16; 64];
        let n = GetClassNameW(h, &mut class);
        if from_wide(&class[..n as usize]) == "ApplicationFrameWindow" {
            // The frame belongs to Windows; the app inside is only named by a property.
            let store: IPropertyStore = SHGetPropertyStoreForWindow(h).ok()?;
            let id = store.GetValue(&PKEY_AppUserModel_ID).ok()?.to_string();
            return (!id.is_empty()).then(|| APPS_FOLDER.to_string() + &id);
        }
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 1024];
        let mut n = buf.len() as u32;
        let packaged = !on_wine()
            && GetApplicationUserModelId(p, &mut n, Some(PWSTR(buf.as_mut_ptr()))) == ERROR_SUCCESS;
        let target = if packaged {
            Some(APPS_FOLDER.to_string() + &from_wide(&buf))
        } else {
            n = buf.len() as u32;
            QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut n)
                .is_ok()
                .then(|| from_wide(&buf[..n as usize]))
        };
        let _ = CloseHandle(p);
        target
    }
}

/// Wine, where we test, has no Store apps and ends programs that ask about them.
fn on_wine() -> bool {
    use windows::{core::s, Win32::System::LibraryLoader::*};
    static WINE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *WINE.get_or_init(|| unsafe {
        let ntdll = GetModuleHandleW(w!("ntdll.dll"));
        ntdll.is_ok_and(|m| GetProcAddress(m, s!("wine_get_version")).is_some())
    })
}

/// Program and icon file of a shortcut; either may be empty.
fn read_link(path: &str) -> windows::core::Result<(String, String)> {
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        let file: IPersistFile = link.cast()?;
        file.Load(PCWSTR(wide(path).as_ptr()), STGM_READ)?;
        let (mut target, mut icon, mut index) = ([0u16; 1024], [0u16; 1024], 0);
        link.GetPath(&mut target, std::ptr::null_mut(), 0)?;
        let _ = link.GetIconLocation(&mut icon, &mut index);
        Ok((from_wide(&target), from_wide(&icon)))
    }
}

fn is_link(target: &str) -> bool {
    target.to_lowercase().ends_with(".lnk")
}

/// The program a shortcut points at. Other targets are returned as they are.
pub fn resolve(target: &str) -> String {
    match is_link(target).then(|| read_link(target)) {
        Some(Ok((exe, _))) if !exe.is_empty() => exe,
        _ => target.to_string(),
    }
}

/// Where the icon is. A shortcut without an icon of its own shows that of its program,
/// taken from there so that it comes without the little arrow.
pub fn icon_source(target: &str) -> String {
    match is_link(target).then(|| read_link(target)) {
        Some(Ok((exe, icon))) if !exe.is_empty() && (icon.is_empty() || icon.eq_ignore_ascii_case(&exe)) => {
            exe
        }
        _ => target.to_string(),
    }
}

#[derive(Default)]
pub struct Names(HashMap<String, String>);

impl Names {
    /// What people call this program.
    pub fn get(&mut self, target: &str) -> String {
        if let Some(n) = self.0.get(target) {
            return n.clone();
        }
        let stem = || {
            let s = Path::new(target).file_stem().unwrap_or_default().to_string_lossy();
            let mut c = s.chars();
            c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
        };
        let name = if target.starts_with(APPS_FOLDER) || target.starts_with("::") {
            shell_name(target)
        } else if target.to_lowercase().ends_with(".exe") {
            description(target)
        } else {
            None
        };
        let name = name.filter(|n| !n.trim().is_empty()).unwrap_or_else(stem);
        self.0.insert(target.to_string(), name.clone());
        name
    }
}

fn shell_name(target: &str) -> Option<String> {
    unsafe {
        let item: IShellItem = SHCreateItemFromParsingName(PCWSTR(wide(target).as_ptr()), None).ok()?;
        take(item.GetDisplayName(SIGDN_NORMALDISPLAY).ok()?)
    }
}

/// Copy a string the system allocated, and free it.
pub fn take(p: PWSTR) -> Option<String> {
    unsafe {
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const _));
        s
    }
}

/// The description inside an .exe, such as "Google Chrome".
fn description(exe: &str) -> Option<String> {
    unsafe {
        let file = wide(exe);
        let file = PCWSTR(file.as_ptr());
        let size = GetFileVersionInfoSizeW(file, None);
        if size == 0 {
            return None;
        }
        let mut data = vec![0u8; size as usize];
        GetFileVersionInfoW(file, None, size, data.as_mut_ptr().cast()).ok()?;
        let ask = |what: &str| -> Option<&[u16]> {
            let (mut p, mut n) = (std::ptr::null_mut(), 0u32);
            let what = wide(what);
            let found = VerQueryValueW(data.as_ptr().cast(), PCWSTR(what.as_ptr()), &mut p, &mut n);
            (found.as_bool() && n > 0).then(|| std::slice::from_raw_parts(p as *const u16, n as usize))
        };
        // This one counts bytes; the texts below count characters.
        let lang = ask("\\VarFileInfo\\Translation")?;
        let path = format!(
            "\\StringFileInfo\\{:04x}{:04x}\\FileDescription",
            lang.first()?,
            *(lang.as_ptr().add(1))
        );
        ask(&path).map(from_wide)
    }
}

/// Open a program, file, folder or address, as a double click would.
pub fn open(target: &str) {
    run(target, "");
}

pub fn run(target: &str, args: &str) {
    let (target, args) = (wide(target), wide(args));
    // The shell may take its time, above all with network drives.
    std::thread::spawn(move || unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
        ShellExecuteW(None, w!("open"), PCWSTR(target.as_ptr()), PCWSTR(args.as_ptr()), None, SW_SHOWNORMAL);
    });
}

pub fn focus(h: HWND) {
    unsafe {
        if IsIconic(h).as_bool() {
            let _ = ShowWindowAsync(h, SW_RESTORE);
        }
        let _ = SetForegroundWindow(h);
    }
}

/// Fill the screen, or go back to the old size.
pub fn zoom(h: HWND) {
    unsafe {
        let _ = ShowWindowAsync(h, if IsZoomed(h).as_bool() { SW_RESTORE } else { SW_MAXIMIZE });
    }
}

/// Fill one half of the space that the bar and the dock leave free.
pub fn half(h: HWND, right: bool) {
    unsafe {
        if IsZoomed(h).as_bool() || IsIconic(h).as_bool() {
            let _ = ShowWindow(h, SW_RESTORE);
        }
        let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut m);
        let (mut outer, mut seen) = (RECT::default(), RECT::default());
        let _ = GetWindowRect(h, &mut outer);
        let size = size_of::<RECT>() as u32;
        let p = (&raw mut seen).cast();
        if DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, p, size).is_err() {
            seen = outer;
        }
        let w = m.rcWork;
        let mid = (w.left + w.right) / 2;
        let (l, r) = if right { (mid, w.right) } else { (w.left, mid) };
        // Windows have invisible borders; what is seen should fill the half.
        let (l, t) = (l - (seen.left - outer.left), w.top - (seen.top - outer.top));
        let (r, b) = (r + outer.right - seen.right, w.bottom + outer.bottom - seen.bottom);
        let _ = SetWindowPos(h, None, l, t, r - l, b - t, SWP_NOZORDER | SWP_ASYNCWINDOWPOS);
    }
}

/// End the program of this window without asking it.
pub fn kill(h: HWND) {
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(h, Some(&mut pid));
        if let Ok(p) = OpenProcess(PROCESS_TERMINATE, false, pid) {
            let _ = TerminateProcess(p, 1);
            let _ = CloseHandle(p);
        }
    }
}

pub fn minimize(h: HWND) {
    unsafe {
        let _ = ShowWindowAsync(h, SW_MINIMIZE);
    }
}

/// Ask a window to close; it may still ask to save.
pub fn close(h: HWND) {
    unsafe {
        let _ = PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0));
    }
}

/// The dock for a first run: what is pinned to the Windows taskbar.
pub fn first_pins() -> Vec<String> {
    let mut pins = Vec::new();
    let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    pins.push(format!(r"{root}\explorer.exe"));
    if let Ok(data) = std::env::var("APPDATA") {
        let dir = data + r"\Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar";
        let mut links: Vec<String> = std::fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path().to_string_lossy().into_owned())
            .filter(|p| p.to_lowercase().ends_with(".lnk"))
            .filter(|p| !resolve(p).to_lowercase().ends_with("explorer.exe"))
            .filter(|p| !p.ends_with("File Explorer.lnk"))
            .collect();
        links.sort_by_key(|l| l.to_lowercase());
        pins.extend(links);
    }
    if pins.len() == 1 {
        for exe in [r"system32\notepad.exe", r"system32\mspaint.exe"] {
            let p = format!(r"{root}\{exe}");
            if Path::new(&p).exists() {
                pins.push(p);
            }
        }
    }
    pins
}
