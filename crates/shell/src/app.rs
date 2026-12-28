//! Start, main loop, and the wiring between the parts.

use crate::{
    apps,
    bar::{Bar, Part, NETWORKS, WINDOWS},
    calendar::Calendar,
    cx::{Act, Cx},
    dock::Dock,
    finder::{self, Finder},
    genie::{self, Genie},
    grid::{Grid, What},
    live::{Countdown, Live},
    menu::{List, Menu},
    mission::Mission,
    panel::Panel,
    settings::Settings,
    speed::{self, Speed},
    store,
    switcher::{self, Key, Switcher},
    taskbar,
    update::{self, VERSION},
    wifi,
    wifi::Found,
    win::{self, wide, Event, CLASS, WM_ASK_QUIT},
    worker::{Entry, News, Sound, Workers},
};
use flow_core::config::{Config, Corner, Look, Motion, ICON_MAX, ICON_MIN, WAVE};
use std::{
    ffi::c_void,
    sync::atomic::{AtomicBool, AtomicPtr, Ordering},
    time::{Duration, Instant},
};
use windows::{
    core::{w, Result, PCWSTR},
    Win32::{
        Foundation::*,
        Graphics::{
            Dwm::{DwmEnableMMCSS, DwmFlush, DwmGetCompositionTimingInfo, DWM_TIMING_INFO},
            Gdi::{MonitorFromPoint, MonitorFromWindow, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTOPRIMARY},
        },
        System::{
            Com::*, Console::*, Performance::QueryPerformanceFrequency, Power::SetSuspendState, Registry::*,
            Shutdown::LockWorkStation, SystemInformation::GetTickCount, Threading::*,
        },
        UI::{Accessibility::*, HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
};

pub const REFRESH: usize = 1;
pub const CLOCK: usize = 2;
const LOOK: usize = 3;
const BORDER: usize = 4;
const FIT: usize = 5;
const MOVE: usize = 6;
const UPDATE: usize = 7;
const QUIET: usize = 8;
const SECOND: usize = 9;
const ZOOM: usize = 10;
const SWITCH: usize = 21;
/// Between two looks for a new version, in milliseconds.
const UPDATE_EVERY: u32 = 3 * 60 * 60 * 1000;
const HOTKEY: i32 = 1;
const HOTKEY_MISSION: i32 = 2;
/// Menu entries of Force Quit and Recent Items.
const FORCE: usize = 2000;
const RECENT: usize = 3000;
const RUN: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
const APPROVED: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run");
const NAME: PCWSTR = w!("Windows Flow");

const HELP: &str = "Windows Flow: a dock, menu bar and search for Windows

  windows-flow              start
  windows-flow --quit       end the running copy
  windows-flow --restore    show the Windows taskbar again, whatever happened
  windows-flow --speed      show every movement once and write speed.txt
  windows-flow --version    print the version
";

pub fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [] => {}
        ["--after", pid] => update::wait_for(pid.parse().unwrap_or(0)),
        ["--guard", pid] => return taskbar::guard(pid.parse().unwrap_or(0)),
        ["--quit"] => return ask_quit(),
        ["--restore"] => {
            ask_quit();
            genie::give_back();
            taskbar::restore();
            return taskbar::show();
        }
        ["--speed"] => {
            ask_quit();
            std::thread::sleep(Duration::from_secs(2));
        }
        ["--version"] => return say(&format!("Windows Flow {VERSION}\n")),
        _ => return say(HELP),
    }
    update::home();
    end_old_name();
    std::panic::set_hook(Box::new(|info| {
        store::write("crash.txt", &format!("Windows Flow {}\n{info}\n", VERSION));
    }));
    unsafe {
        // One copy at a time. The handle stays open until we end.
        let one = CreateMutexW(None, false, w!("Local\\WindowsFlowIsRunning"));
        if one.is_err() || GetLastError() == ERROR_ALREADY_EXISTS {
            return;
        }
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
    }
    // In case an earlier copy and its guard were both killed.
    taskbar::restore();
    genie::give_back();
    if let Err(e) = run(args.first().is_some_and(|a| a == "--speed")) {
        store::write("crash.txt", &format!("Could not start: {e}\n"));
    }
    genie::give_back();
    taskbar::restore();
}

fn say(text: &str) {
    unsafe {
        let _ = AttachConsole(ATTACH_PARENT_PROCESS);
    }
    print!("{text}");
}

/// Until version 0.7 this program was called Taranga. End such a copy, and take over its
/// place among the programs that start at login.
fn end_old_name() {
    unsafe {
        let class = w!("TarangaWindow");
        if let Ok(h) = FindWindowW(class, w!("Taranga Dock")) {
            let _ = PostMessageW(Some(h), WM_ASK_QUIT, WPARAM(0), LPARAM(0));
            for _ in 0..50 {
                if FindWindowW(class, w!("Taranga Dock")).is_err() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            // Its guard ends a moment later.
            std::thread::sleep(Duration::from_millis(300));
        }
        if RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, w!("Taranga")).is_ok() {
            login(Some(true));
        }
    }
}

fn ask_quit() {
    unsafe {
        if let Ok(h) = FindWindowW(CLASS, w!("Windows Flow Dock")) {
            let _ = PostMessageW(Some(h), WM_ASK_QUIT, WPARAM(0), LPARAM(0));
        }
    }
}

/// Windows that appear, vanish or come to the front end up here. The work is put off a
/// moment, because these events come in bursts.
unsafe extern "system" fn window_event(
    _: HWINEVENTHOOK,
    event: u32,
    h: HWND,
    object: i32,
    child: i32,
    _: u32,
    _: u32,
) {
    if object != OBJID_WINDOW.0 || child != 0 || h.is_invalid() {
        return;
    }
    // Explorer brings its taskbar back when the pointer touches the edge. No waiting here.
    if taskbar::is_bar(h) {
        return taskbar::keep_hidden();
    }
    if event == EVENT_OBJECT_LOCATIONCHANGE {
        // Comes for every pixel of a drag, and before the window counts as maximised. So
        // only remember which window it was, and look at it a moment later.
        if GetAncestor(h, GA_ROOT) != h {
            return;
        }
        // Changes of this kind are shown, so they must not wait.
        let zoomed = if IsZoomed(h).as_bool() { h.0 } else { std::ptr::null_mut() };
        MOVED.store(h.0, Ordering::Relaxed);
        let dock = Some(HWND(DOCK.load(Ordering::Relaxed)));
        if ZOOMED.swap(zoomed, Ordering::Relaxed) != zoomed {
            win::push(Event::Zoomed(h));
        } else {
            // This may be the only word we get, and the window counts as maximised only now.
            SetTimer(dock, ZOOM, 10, None);
        }
        if !MOVE_PENDING.swap(true, Ordering::Relaxed) {
            SetTimer(Some(HWND(DOCK.load(Ordering::Relaxed))), MOVE, 90, None);
        }
        return;
    }
    if event != EVENT_SYSTEM_FOREGROUND && GetAncestor(h, GA_ROOT) != h && event != EVENT_OBJECT_DESTROY {
        return;
    }
    match event {
        EVENT_SYSTEM_MINIMIZESTART => win::push(Event::Minimised(h)),
        EVENT_SYSTEM_MINIMIZEEND => win::push(Event::Restored(h)),
        EVENT_SYSTEM_FOREGROUND => {
            // Explorer's window for what follows three or four fingers. The second one only
            // comes in between.
            let mut name = [0u16; 32];
            let n = GetClassNameW(h, &mut name) as usize;
            let name = String::from_utf16_lossy(&name[..n]);
            let fingers = name == "AppThumbnailWindow";
            if name == "ForegroundStaging" {
                win::push(Event::Expect);
            } else if FINGERS.swap(fingers, Ordering::Relaxed) != fingers {
                win::push(Event::Fingers(fingers));
            }
        }
        _ => {}
    }
    // Not restarted by later events, or a busy program could put it off for ever.
    if !PENDING.swap(true, Ordering::Relaxed) {
        SetTimer(Some(HWND(DOCK.load(Ordering::Relaxed))), REFRESH, 60, None);
    }
}

static ZOOMED: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
static MOVED: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
static MOVE_PENDING: AtomicBool = AtomicBool::new(false);
static FINGERS: AtomicBool = AtomicBool::new(false);
static PENDING: AtomicBool = AtomicBool::new(false);
static DOCK: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());

struct App {
    cx: Cx,
    dock: Dock,
    bar: Bar,
    finder: Finder,
    menu: Menu,
    panel: Panel,
    calendar: Calendar,
    settings: Settings,
    genie: Genie,
    mission: Mission,
    grid: Grid,
    live: Live,
    switcher: Switcher,
    speed: Option<Speed>,
    /// What waits for the end of a movement.
    owed: Vec<Event>,
    /// What the Force Quit menu lists.
    force: Vec<(String, HWND)>,
    recent: Vec<Entry>,
    /// Whether the menu for these shall open when they have been read.
    wants_recent: bool,
    /// The program whose moving windows we hear of.
    followed: (HWINEVENTHOOK, u32),
    /// The menu came from the dock, not from the bar.
    from_dock: bool,
    /// The window in front that is not ours.
    behind: Option<HWND>,
    /// A video or game covers everything, us included.
    fullscreen: bool,
    /// A maximised window has the whole screen; dock and bar wait at its borders.
    immersive: bool,
    maximised: Vec<HWND>,
    /// Windows side by side that have the whole screen in the same way.
    tiles: Vec<HWND>,
    /// Windows that were so and still have to follow the bar as it comes or goes.
    refit: Vec<HWND>,
    /// What the bar and the dock leave free when they are there.
    free: RECT,
    /// The border the pointer rests at.
    border: u8,
    quit: bool,
}

fn run(speed: bool) -> Result<()> {
    full_speed();
    win::register()?;
    let mut dock = Dock::new()?;
    DOCK.store(dock.surf.hwnd.0, Ordering::Relaxed);
    let bar = Bar::new()?;
    let finder = Finder::new()?;
    let mut cfg = store::load_config();
    if cfg.pins.is_none() {
        cfg.pins = Some(apps::first_pins());
        store::save_config(&cfg);
    }
    let workers = Workers::start(dock.surf.hwnd);
    let cx = Cx::new(cfg, workers);
    if cx.cfg.hide_taskbar {
        taskbar::hide();
    }
    if cx.cfg.genie && !cx.calm {
        genie::take_over();
    }
    dock.dirty = true;
    let mut app = App {
        cx,
        dock,
        bar,
        finder,
        menu: Menu::new()?,
        panel: Panel::new()?,
        calendar: Calendar::new()?,
        settings: Settings::new()?,
        genie: Genie::default(),
        mission: Mission::new(),
        grid: Grid::new()?,
        live: Live::new()?,
        switcher: Switcher::new()?,
        speed: speed.then(Speed::new),
        owed: Vec::new(),
        force: Vec::new(),
        recent: Vec::new(),
        wants_recent: false,
        followed: Default::default(),
        from_dock: false,
        behind: None,
        fullscreen: false,
        immersive: false,
        maximised: Vec::new(),
        tiles: Vec::new(),
        refit: Vec::new(),
        free: RECT::default(),
        border: 0,
        quit: false,
    };
    // Out of the box we start with Windows. Written anew each time, for the file may have
    // been moved. Not from a build of a developer.
    app.bar.login = login((app.cx.cfg.login && !speed && update::possible()).then_some(true));
    // First who is there: a maximised window has the whole screen, and must not be pushed
    // down for the bar and up again.
    app.refresh();
    app.arrange();
    app.cx.workers.sound(Sound::Live(app.cx.cfg.live));
    if app.flows() {
        app.genie.warm();
    }
    switcher::take(app.cx.cfg.switcher && !speed, app.dock.surf.hwnd);
    app.tick();
    if update::possible() {
        // Not in the rush of starting up.
        unsafe {
            SetTimer(Some(app.dock.surf.hwnd), UPDATE, 20_000, None);
        }
    }

    unsafe {
        let hot = MOD_NOREPEAT | MOD_ALT;
        let hwnd = Some(app.dock.surf.hwnd);
        if RegisterHotKey(hwnd, HOTKEY, hot, VK_SPACE.0 as u32).is_err() {
            // Another launcher has Alt+Space.
            let _ = RegisterHotKey(hwnd, HOTKEY, hot | MOD_CONTROL, VK_SPACE.0 as u32);
        }
        let up = MOD_NOREPEAT | MOD_CONTROL | MOD_WIN;
        let _ = RegisterHotKey(hwnd, HOTKEY_MISSION, up, VK_UP.0 as u32);
        // Tells which windows ask for attention.
        let _ = RegisterShellHookWindow(app.dock.surf.hwnd);
        let flags = WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS;
        for (a, b) in [
            (EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND),
            (EVENT_SYSTEM_MOVESIZEEND, EVENT_SYSTEM_MOVESIZEEND),
            (EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND),
            (EVENT_OBJECT_DESTROY, EVENT_OBJECT_HIDE),
            (EVENT_OBJECT_CLOAKED, EVENT_OBJECT_UNCLOAKED),
        ] {
            SetWinEventHook(a, b, None, Some(window_event), 0, 0, flags);
        }
    }
    app.run();
    Ok(())
}

impl App {
    fn run(&mut self) {
        let mut last = Instant::now();
        let mut moving = false;
        let mut period = None;
        loop {
            let mut msg = MSG::default();
            unsafe {
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
            let mut news = false;
            let mut later = Vec::new();
            while let Some(e) = win::next() {
                if self.can_wait(&e) {
                    if !later.contains(&e) && !self.owed.contains(&e) {
                        later.push(e);
                    }
                    continue;
                }
                news = true;
                self.handle(e);
            }
            self.owed.append(&mut later);
            if !self.owed.is_empty() && !self.genie.busy() {
                news = true;
                for e in std::mem::take(&mut self.owed) {
                    self.handle(e);
                }
            }
            self.speed_test();
            if self.quit {
                break;
            }
            moving |= self.speed.is_some();
            // Woken for nothing of ours, as by the pointer over other windows.
            if !news && !moving && !self.dock.dirty && !self.bar.dirty {
                unsafe {
                    MsgWaitForMultipleObjectsEx(None, INFINITE, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
                }
                continue;
            }
            // After a rest the clock starts at one ordinary frame, not at the whole rest.
            let now = Instant::now();
            let passed = (now - last).as_secs_f32();
            if !moving {
                period = refresh_period();
            }
            // Steps of whole screen pictures: a thread that woke a little late or early must
            // not make a movement uneven, for the screen shows them evenly.
            let dt = match period {
                _ if !moving => period.unwrap_or(1.0 / 120.0),
                Some(p) => ((passed / p).round().max(1.0) * p).min(0.1),
                None => passed.min(0.1),
            };
            let late = moving && passed > 1.6 * period.unwrap_or(1.0 / 60.0);
            last = now;
            let d = self.dock.step(dt, &mut self.cx);
            let b = self.bar.step(dt, &self.cx);
            let f = self.finder.step(dt, &self.cx);
            if !self.fullscreen {
                if d || self.dock.dirty {
                    self.dock.paint(&mut self.cx);
                    self.dock.surf.show(true);
                }
                if self.cx.cfg.menu_bar && (b || self.bar.dirty) {
                    self.bar.paint(&mut self.cx);
                    self.bar.surf.show(self.bar.visible());
                }
            }
            if self.finder.surf.visible && self.finder.dirty {
                self.finder.paint(&mut self.cx);
            } else if self.finder.surf.visible && f {
                self.finder.fade(&self.cx);
            }
            let m = self.menu.step(dt, &self.cx);
            if self.menu.sheet.surf.visible && self.menu.sheet.dirty {
                self.menu.paint(&mut self.cx);
            } else if self.menu.sheet.surf.visible && m {
                self.menu.sheet.fade(&self.cx);
            }
            let p = self.panel.step(dt, &self.cx);
            if self.panel.sheet.surf.visible && self.panel.sheet.dirty {
                self.panel.paint(&mut self.cx);
            } else if self.panel.sheet.surf.visible && p {
                self.panel.sheet.fade(&self.cx);
            }
            let k = self.calendar.sheet.step(dt, &self.cx);
            if self.calendar.sheet.surf.visible && self.calendar.sheet.dirty {
                self.calendar.paint(&mut self.cx);
            } else if self.calendar.sheet.surf.visible && k {
                self.calendar.sheet.fade(&self.cx);
            }
            let t = self.settings.step(dt, &self.cx);
            if self.settings.sheet.surf.visible && self.settings.sheet.dirty {
                self.settings.paint(&mut self.cx);
            } else if self.settings.sheet.surf.visible && t {
                self.settings.sheet.fade(&self.cx);
            }
            let n = self.mission.step(dt, &mut self.cx);
            let q = self.grid.sheet.step(dt, &self.cx);
            if self.grid.sheet.surf.visible && self.grid.sheet.dirty {
                self.grid.paint(&mut self.cx);
            } else if self.grid.sheet.surf.visible && q {
                self.grid.sheet.fade(&self.cx);
            }
            let v = self.live.sheet.step(dt, &self.cx);
            if self.live.sheet.surf.visible && self.live.sheet.dirty {
                self.live.paint(&mut self.cx);
            } else if self.live.sheet.surf.visible && v {
                self.live.sheet.fade(&self.cx);
            }
            let s = self.switcher.sheet.step(dt, &self.cx);
            if self.switcher.sheet.surf.visible && self.switcher.sheet.dirty {
                self.switcher.paint(&mut self.cx);
            } else if self.switcher.sheet.surf.visible && s {
                self.switcher.sheet.fade(&self.cx);
            }
            let g = self.genie.step(dt, passed, late, &[self.dock.surf.hwnd, self.bar.surf.hwnd]);
            moving = d || b || f || m || p || k || g || t || n || q || v || s;
            if let Some(s) = &mut self.speed {
                let period = period.unwrap_or(1.0 / 60.0) * 1000.0;
                s.frame(passed * 1000.0, now.elapsed().as_secs_f32() * 1000.0, period);
                moving = true;
            }
            if moving {
                // Wait until the screen has taken this frame.
                let t = Instant::now();
                let ok = unsafe { DwmFlush() }.is_ok();
                if !ok || t.elapsed() < Duration::from_micros(500) && now.elapsed() < Duration::from_millis(3)
                {
                    std::thread::sleep(Duration::from_millis(6));
                }
            } else {
                // Nothing to do: sleep until something happens.
                unsafe {
                    MsgWaitForMultipleObjectsEx(None, INFINITE, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
                }
            }
        }
        // Give edges back before the taskbar returns.
        self.dock.edge.give_up();
        self.bar.edge.give_up();
    }

    /// The next step of `--speed`.
    fn speed_test(&mut self) {
        let Some(s) = &mut self.speed else { return };
        let next = s.next();
        let ours = [self.dock.surf.hwnd, self.bar.surf.hwnd];
        let form = self.settings.sheet.surf.hwnd;
        let (x, y) = self.dock.spot(&self.cx, true);
        let icon = RECT { left: x - 24, top: y + 20, right: x + 24, bottom: y + 68 };
        match next {
            speed::Do::Nothing => {}
            speed::Do::Dock(at) => {
                self.dock.call();
                let w = self.dock.surf.w as f32;
                self.dock.moved((w * (0.2 + 0.6 * at)) as i32);
            }
            speed::Do::LeaveDock => self.dock.left(),
            speed::Do::Panel(true) => self.act(Act::Controls),
            speed::Do::Panel(false) | speed::Do::Mission(false) => self.close_sheets(),
            speed::Do::Settings(true) => self.act(Act::Settings),
            speed::Do::Settings(false) => self.settings.sheet.close(),
            speed::Do::In(whole) => {
                self.genie.only_whole = whole;
                self.genie.saw(form);
                self.genie.close(form, icon, &ours);
                self.settings.sheet.surf.show(false);
            }
            speed::Do::Back => {
                self.settings.sheet.surf.show(true);
                self.genie.came_back(form, Some(icon), &ours);
            }
            // The largest window there is. It stays where it is; only its picture moves.
            speed::Do::BigIn(_) | speed::Do::BigBack(_) | speed::Do::BigZoom => {
                let size = |h: &HWND| {
                    let r = crate::stage::frame(*h);
                    (r.right - r.left) * (r.bottom - r.top)
                };
                if let Some(big) = apps::shown().into_iter().max_by_key(size) {
                    self.genie.only_whole = matches!(next, speed::Do::BigIn(true) | speed::Do::BigBack(true));
                    self.genie.saw(big);
                    match next {
                        speed::Do::BigIn(_) => self.genie.close(big, icon, &ours),
                        speed::Do::BigBack(_) => self.genie.came_back(big, Some(icon), &ours),
                        _ => self.genie.grow(big, &ours),
                    }
                }
            }
            speed::Do::Several(inward) => {
                let mut all = apps::shown();
                all.truncate(4);
                self.genie.several(&all, inward, icon, &ours);
            }
            speed::Do::Mission(true) => self.act(Act::MissionControl),
            speed::Do::End => {
                let hz = refresh_period().map_or(0.0, |p| 1.0 / p);
                let about = format!(
                    "Windows Flow {VERSION}, {hz:.1} Hz, {}x{} at {}%, animations {}\n",
                    self.cx.width(),
                    self.cx.height(),
                    self.cx.scale * 100.0,
                    if self.cx.calm { "off" } else { "on" }
                );
                store::write("speed.txt", &self.speed.take().map_or_else(String::new, |s| s.report(&about)));
                self.quit = true;
            }
        }
    }

    /// Tell the bar what is going on.
    fn show_live(&mut self) {
        self.bar.live = self.live.now(&self.cx);
        let t = self.live.timer;
        self.bar.timer = t.map(|t| (flow_core::timer::show(t.left()), t.over()));
        self.bar.dirty = true;
        self.live.sheet.dirty = self.live.sheet.open;
        let dock = Some(self.dock.surf.hwnd);
        unsafe {
            if t.is_some_and(|t| t.runs()) {
                SetTimer(dock, SECOND, 250, None);
            } else {
                let _ = KillTimer(dock, SECOND);
            }
        }
    }

    fn handle(&mut self, e: Event) {
        let (dock, bar, find) = (self.dock.surf.hwnd, self.bar.surf.hwnd, self.finder.surf.hwnd);
        let (menu, panel) = (self.menu.sheet.surf.hwnd, self.panel.sheet.surf.hwnd);
        let month = self.calendar.sheet.surf.hwnd;
        // The dock and the bar never take the keyboard, so a click on them does not close
        // what is open by itself. It closes that and does nothing else.
        if let Event::Click(h, ..) | Event::Menu(h, ..) | Event::Middle(h, ..) = e {
            if (h == dock || h == bar)
                && (self.menu.sheet.open
                    || self.panel.sheet.open
                    || self.calendar.sheet.open
                    || self.grid.sheet.open
                    || self.live.sheet.open
                    || self.mission.is_open())
            {
                return self.close_sheets();
            }
        }
        let form = self.settings.sheet.surf.hwnd;
        let card = self.live.sheet.surf.hwnd;
        let row = self.switcher.sheet.surf.hwnd;
        let (grid, stage) = (self.grid.sheet.surf.hwnd, self.mission.window());
        match e {
            Event::Close(h) if h == form => self.settings.sheet.close(),
            Event::Close(h) if h == dock || h == bar => self.quit = true,
            Event::Close(_) => self.close_sheets(),
            Event::Move(h, x, y) if Some(h) == stage => self.mission.moved(x, y),
            Event::Click(h, x, y) if Some(h) == stage => self.mission.click(x, y),
            Event::Blur(h) if Some(h) == stage => self.mission.blurred(),
            Event::Key(k) if self.mission.is_open() => self.mission.key(k),
            Event::Move(h, x, y) if h == grid => self.grid.moved(&self.cx, x, y),
            Event::Click(h, x, y) if h == grid => {
                self.grid.click(&self.cx, x, y);
                if !self.grid.sheet.open {
                    self.release_dock();
                }
            }
            Event::Wheel(h, by) if h == grid => self.grid.wheel(by),
            Event::Blur(h) if h == grid && self.grid.sheet.open => {
                self.grid.sheet.blurred();
                if !self.grid.sheet.open {
                    self.release_dock();
                }
            }
            Event::Key(k) if self.grid.sheet.open => {
                self.grid.key(k);
                if !self.grid.sheet.open {
                    self.release_dock();
                    self.give_back();
                }
            }
            Event::Char(c) if self.grid.sheet.open => self.grid.char(c),
            Event::Countdown(seconds) => {
                self.live.timer = Some(Countdown::new(seconds));
                self.show_live();
            }
            Event::Timer(SECOND) => {
                // Looked at four times a second, painted when it says something new.
                let now = self.live.timer.map(|t| (flow_core::timer::show(t.left()), t.over()));
                if now != self.bar.timer {
                    let rings = now.as_ref().is_some_and(|n| n.1);
                    self.show_live();
                    if rings {
                        ring();
                    }
                }
            }
            Event::Move(h, x, y) if h == card => self.live.moved(&self.cx, x, y),
            Event::Leave(h) if h == card => self.live.left(),
            Event::Click(h, x, y) if h == card => {
                self.live.click(&self.cx, x, y);
                self.show_live();
                if !self.live.sheet.open {
                    self.release_dock();
                }
            }
            Event::Blur(h) if h == card && self.live.sheet.open => {
                self.live.sheet.blurred();
                if !self.live.sheet.open {
                    self.release_dock();
                    self.show_live();
                }
            }
            Event::Key(k) if self.live.sheet.open => {
                self.live.key(k);
                if !self.live.sheet.open {
                    self.release_dock();
                    self.show_live();
                    self.give_back();
                }
            }
            Event::Click(h, x, _) if h == bar && self.bar.live_at(x).is_some() => {
                if let Some((what, x)) = self.bar.live_at(x) {
                    self.bar.open = Some(Part::Live(what));
                    let y = self.bar.below(&self.cx);
                    self.live.open(&mut self.cx, what, x, y);
                    self.show_live();
                }
            }
            // As on macOS, a right click hides it for as long as it goes on.
            Event::Menu(h, x, _) if h == bar && self.bar.live_at(x).is_some() => {
                if let Some((what, _)) = self.bar.live_at(x) {
                    self.live.hide(what);
                    self.show_live();
                }
            }
            Event::Corner(at) => {
                let pressed = unsafe { GetAsyncKeyState(VK_LBUTTON.0 as i32) } < 0;
                if let Some(at) = at.filter(|_| !pressed && !self.fullscreen) {
                    let act = match self.cx.cfg.corners[at] {
                        Corner::Nothing => return,
                        Corner::MissionControl => Act::MissionControl,
                        Corner::Desktop => Act::Desktop,
                        Corner::Apps => Act::Apps,
                        Corner::Search => Act::Search,
                        Corner::Notifications => Act::Notifications,
                        Corner::Lock => Act::Lock,
                    };
                    self.act(act);
                }
            }
            Event::Act(a) => self.act(a),
            Event::Expose(h) => {
                let all = apps::running().into_iter().find(|r| r.windows.contains(&h));
                let all = all.map(|r| r.windows).unwrap_or_default();
                self.mission.open(&self.cx, &[dock, bar], Some(&all));
            }
            Event::Attention(h) => self.dock.attention(h),
            Event::Down(h, x, y) | Event::Move(h, x, y) if h == form => {
                let down = matches!(e, Event::Down(..));
                let s = &mut self.settings;
                if if down { s.down(&mut self.cx, x, y) } else { s.moved(&mut self.cx, x, y) } {
                    self.arrange();
                }
            }
            Event::Leave(h) if h == form => self.settings.left(),
            Event::Click(h, x, y) if h == form => {
                if let Some(a) = self.settings.click(&mut self.cx, x, y) {
                    self.act(a);
                }
                store::save_config(&self.cx.cfg);
                self.settings.refresh(self.bar.login);
                if !self.settings.sheet.open {
                    self.give_back();
                }
            }
            Event::Key(k) if self.settings.sheet.open && unsafe { GetForegroundWindow() } == form => {
                self.settings.key(&self.cx, k);
                if !self.settings.sheet.open {
                    self.give_back();
                }
            }
            Event::Move(h, x, y) if h == menu => self.menu.moved(&self.cx, x, y),
            Event::Leave(h) if h == menu => self.menu.left(),
            Event::Click(h, x, y) | Event::Menu(h, x, y) if h == menu => {
                // A click on a separator chooses nothing and leaves the menu open.
                if let Some(id) = self.menu.click(&self.cx, x, y) {
                    self.picked(Some(id));
                }
            }
            Event::Blur(h) if h == menu && self.menu.sheet.open => {
                self.menu.sheet.blurred();
                if !self.menu.sheet.open {
                    self.release_dock();
                }
            }
            Event::Move(h, x, y) if h == month => self.calendar.moved(&self.cx, x, y),
            Event::Leave(h) if h == month => self.calendar.left(),
            Event::Click(h, x, y) if h == month => {
                self.calendar.click(&self.cx, x, y);
                if !self.calendar.sheet.open {
                    self.release_dock();
                }
            }
            Event::Wheel(h, by) if h == month => self.calendar.wheel(by),
            Event::Blur(h) if h == month && self.calendar.sheet.open => {
                self.calendar.sheet.blurred();
                if !self.calendar.sheet.open {
                    self.release_dock();
                }
            }
            Event::Key(k) if self.calendar.sheet.open => {
                self.calendar.key(k);
                if !self.calendar.sheet.open {
                    self.release_dock();
                    self.give_back();
                }
            }
            Event::Move(h, x, y) if h == panel => self.panel.moved(&self.cx, x, y),
            Event::Leave(h) if h == panel => self.panel.left(),
            Event::Down(h, x, y) if h == panel => self.panel.down(&self.cx, x, y),
            Event::Click(h, x, y) if h == panel => {
                if let Some(a) = self.panel.click(&self.cx, x, y) {
                    self.act(a);
                }
            }
            Event::Wheel(h, by) if h == panel => self.panel.wheel(&self.cx, by),
            Event::Blur(h) if h == panel && self.panel.sheet.open => {
                self.panel.sheet.blurred();
                if !self.panel.sheet.open {
                    self.cx.workers.sound(Sound::Detail(false));
                    self.release_dock();
                }
            }
            Event::Key(k) if self.menu.sheet.open => {
                let id = self.menu.key(k);
                if id.is_some() || !self.menu.sheet.open {
                    self.picked(id);
                }
            }
            Event::Key(k) if self.panel.sheet.open => {
                self.panel.key(&self.cx, k);
                if !self.panel.sheet.open {
                    self.release_dock();
                    self.give_back();
                }
            }
            Event::Move(h, x, _) if h == dock => {
                if !self.dock.drag(&mut self.cx) {
                    self.dock.moved(x);
                }
            }
            Event::Down(h, x, _) if h == dock => self.dock.down(&self.cx, x),
            Event::Move(h, x, _) if h == bar => {
                self.bar.moved(x);
                if let Some(p) = self.bar.slid_to(x).filter(|_| self.menu.sheet.open && !self.from_dock) {
                    self.bar.open = Some(p);
                    self.act(Act::Menu);
                }
            }
            Event::Move(h, x, y) if h == find => self.finder.moved(&self.cx, x, y),
            Event::Leave(h) if h == dock => self.dock.left(),
            Event::Leave(h) if h == bar => self.bar.left(),
            Event::Click(h, x, _) if h == dock => {
                if !self.dock.drop_line(&mut self.cx) {
                    self.dock.click(x);
                }
            }
            Event::Click(h, x, _) | Event::Menu(h, x, _) if h == bar => {
                if let Some(a) = self.bar.click(x) {
                    self.act(a);
                }
            }
            Event::Click(h, x, y) if h == find => self.finder.click(&self.cx, x, y),
            Event::Menu(h, x, _) if h == dock => {
                let (list, at) = self.dock.menu(&self.cx, x);
                self.from_dock = true;
                self.dock.held = true;
                self.dock.dirty = true;
                self.menu.open(&mut self.cx, list, at);
            }
            Event::Middle(h, x, _) if h == dock => self.dock.new_window(x),
            Event::Wheel(h, by) if h == bar => self.bar.wheel(&self.cx, by),
            Event::Key(k) => self.finder.key(k),
            Event::Char(c) => self.finder.char(c),
            Event::Blur(h) if h == find => self.finder.blurred(),
            Event::Border(at) => {
                self.border = at;
                // Not at once: the pointer often only passes, or aims at a corner button.
                let wait = if at == 1 { 220 } else { 90 };
                unsafe {
                    if at == 0 {
                        let _ = KillTimer(Some(dock), BORDER);
                    } else {
                        SetTimer(Some(dock), BORDER, wait, None);
                    }
                }
            }
            Event::Timer(BORDER) => {
                let pressed = unsafe {
                    let _ = KillTimer(Some(dock), BORDER);
                    GetAsyncKeyState(VK_LBUTTON.0 as i32) < 0
                };
                match self.border {
                    // With a button down something is being dragged there.
                    _ if pressed || !self.immersive => {}
                    1 => self.bar.call(),
                    2 => self.dock.call(),
                    _ => {}
                }
            }
            Event::Timer(MOVE) => {
                unsafe {
                    let _ = KillTimer(Some(dock), MOVE);
                }
                MOVE_PENDING.store(false, Ordering::Relaxed);
                let h = HWND(MOVED.load(Ordering::Relaxed));
                self.genie.look_again();
                apps::mend(h);
                if self.is_maximised(h) != self.maximised.contains(&h) || self.side_by_side() != self.tiles {
                    self.refresh();
                }
            }
            Event::Timer(UPDATE) => {
                unsafe {
                    SetTimer(Some(dock), UPDATE, UPDATE_EVERY, None);
                }
                if self.cx.cfg.auto_update && self.bar.updated.is_none() {
                    self.cx.workers.update(false);
                }
            }
            // A new version is in place. Change to it when nobody would see.
            Event::Timer(QUIET) => {
                let mut last = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
                let idle = unsafe {
                    let _ = GetLastInputInfo(&mut last);
                    GetTickCount().wrapping_sub(last.dwTime)
                };
                if idle > 90_000 && !self.fullscreen && !self.immersive {
                    self.act(Act::FinishUpdate);
                }
            }
            Event::Timer(FIT) => {
                unsafe {
                    let _ = KillTimer(Some(dock), FIT);
                }
                self.fit_maximised();
                self.fit_tiles();
            }
            // Our own wish, so the picture can be there before the window goes. When others
            // minimise a window we hear of it a moment too late, and it is gone for one frame.
            Event::Shrink(h) => {
                if self.flows() {
                    if let Some(icon) = self.dock.icon_of(&self.cx, h) {
                        self.genie.saw(h);
                        self.genie.close(h, icon, &[dock, bar]);
                    }
                }
                apps::minimize(h);
            }
            Event::Minimised(h) => {
                if self.flows() {
                    self.genie.left(h, &|h| self.dock.icon_of(&self.cx, h), &[dock, bar]);
                }
            }
            Event::Expect if self.flows() => {
                self.genie.expect(&|h| self.dock.icon_of(&self.cx, h), &[dock, bar]);
            }
            Event::Fingers(on) => self.genie.fingers(on),
            Event::Restored(h) => {
                if self.flows() {
                    self.genie.returned(h, &|h| self.dock.icon_of(&self.cx, h), &[dock, bar]);
                }
                self.make_room(h);
            }
            Event::Switch(key) => {
                if let Some(key) = Key::from(key) {
                    self.switch(key);
                }
            }
            Event::Timer(SWITCH) => {
                if !self.switcher.going() {
                    unsafe {
                        let _ = KillTimer(Some(dock), SWITCH);
                    }
                } else if unsafe { GetAsyncKeyState(VK_MENU.0 as i32) } >= 0 {
                    // Alt was let go where nobody could hear it, as on the lock screen.
                    self.switch(Key::Choose);
                } else if !self.switcher.sheet.open {
                    self.switcher.show(&mut self.cx);
                }
            }
            Event::Move(h, x, y) if h == row => self.switcher.moved(&self.cx, x, y),
            Event::Click(h, x, y) if h == row => {
                if self.switcher.click(&self.cx, x, y) {
                    self.switch(Key::Choose);
                }
            }
            Event::Timer(ZOOM) => {
                unsafe {
                    let _ = KillTimer(Some(dock), ZOOM);
                }
                self.zoomed(HWND(MOVED.load(Ordering::Relaxed)));
            }
            Event::Zoomed(h) => self.zoomed(h),
            Event::Focus(h) => self.focus(h),
            Event::Hotkey(HOTKEY_MISSION) => self.act(Act::MissionControl),
            Event::Hotkey(_) => self.act(Act::Search),
            Event::Timer(REFRESH) => {
                unsafe {
                    let _ = KillTimer(Some(dock), REFRESH);
                }
                self.refresh();
            }
            Event::Timer(CLOCK) => self.tick(),
            Event::Timer(finder::CARET) => self.finder.blink(),
            Event::Wake => self.news(),
            Event::EdgeMoved => self.arrange(),
            Event::Fullscreen => self.refresh(),
            Event::Display => self.look(),
            // One change of theme or wallpaper sends many of these.
            Event::Look => unsafe {
                SetTimer(Some(dock), LOOK, 300, None);
            },
            Event::Timer(LOOK) => {
                unsafe {
                    let _ = KillTimer(Some(dock), LOOK);
                }
                self.look();
            }
            Event::TaskbarCreated => {
                self.dock.edge.forget();
                self.bar.edge.forget();
                taskbar::hide_again();
                self.arrange();
            }
            Event::Quit => self.quit = true,
            _ => {}
        }
    }

    /// Something was chosen from the menu, or nothing.
    fn picked(&mut self, id: Option<usize>) {
        self.release_dock();
        self.give_back();
        let Some(id) = id else { return };
        if id >= RECENT {
            return self.recent.get(id - RECENT).into_iter().for_each(|e| apps::open(&e.target));
        }
        if id >= FORCE {
            if let Some((name, h)) = self.force.get(id - FORCE) {
                force_quit(name.clone(), *h);
            }
            return;
        }
        match Act::from_id(id) {
            Some(a) => self.act(a),
            None if id >= NETWORKS => {
                let Some(Found::Networks(all)) = &self.bar.networks else { return };
                match all.get(id - NETWORKS) {
                    Some(n) if n.joined => {}
                    // One that Windows has the password for, or else its own window asks.
                    Some(wifi::Network { profile: Some(p), .. }) => self.cx.workers.join(p),
                    _ => apps::open("ms-availablenetworks:"),
                }
            }
            None if id >= WINDOWS => {
                if let Some(h) = self.bar.windows.get(id - WINDOWS) {
                    self.focus(*h);
                }
            }
            None if self.from_dock => {
                self.dock.picked(&mut self.cx, id);
                self.refresh();
            }
            None => {}
        }
    }

    fn release_dock(&mut self) {
        self.dock.held = false;
        self.dock.dirty = true;
        self.dock.left();
        self.bar.open = None;
        self.bar.dirty = true;
    }

    fn close_sheets(&mut self) {
        self.menu.sheet.close();
        self.panel.close(&self.cx);
        self.calendar.sheet.close();
        self.grid.sheet.close();
        self.live.sheet.close();
        self.show_live();
        self.mission.close(None);
        self.release_dock();
        self.give_back();
    }

    /// Return the keyboard to the window that had it.
    fn give_back(&self) {
        let front = unsafe { GetForegroundWindow() };
        let ours = [
            self.menu.sheet.surf.hwnd,
            self.panel.sheet.surf.hwnd,
            self.calendar.sheet.surf.hwnd,
            self.settings.sheet.surf.hwnd,
            self.live.sheet.surf.hwnd,
        ];
        if let Some(h) = self.behind.filter(|_| ours.contains(&front)) {
            unsafe {
                let _ = SetForegroundWindow(h);
            }
        }
    }

    fn news(&mut self) {
        while let Ok(n) = self.cx.workers.news.try_recv() {
            match n {
                News::Icon(target, img) => {
                    self.cx.icon_ready(target, img);
                    self.dock.dirty = true;
                    self.bar.dirty |= self.cx.cfg.mark.is_some();
                    self.finder.dirty = self.finder.open;
                }
                News::Networks(n) => {
                    self.bar.networks = Some(n);
                    if self.bar.open == Some(Part::Net) && self.menu.sheet.open && !self.from_dock {
                        let (list, _) = self.bar.menu(&self.cx);
                        self.menu.replace(&mut self.cx, list);
                    }
                }
                News::Mark(path) => {
                    self.cx.cfg.mark = Some(path);
                    self.settings.refresh(self.bar.login);
                    store::save_config(&self.cx.cfg);
                    self.bar.dirty = true;
                }
                News::NoUpdate(asked) => tell(if asked {
                    format!("You have the newest version, {VERSION}.")
                } else {
                    "GitHub could not be reached, or its answer could not be checked. Try again later.".into()
                }),
                // Asked for, so change to it at once.
                News::Updated(_, true) => self.act(Act::FinishUpdate),
                News::Updated(version, false) => {
                    self.bar.updated = Some(version);
                    unsafe {
                        SetTimer(Some(self.dock.surf.hwnd), QUIET, 30_000, None);
                    }
                }
                News::Maximised => self.refresh(),
                News::Playing(media) => {
                    self.live.heard(media);
                    self.show_live();
                }
                News::Detail(media, display) => self.panel.detail(&self.cx, media, display),
                News::Glass(g) => {
                    self.cx.glass = g;
                    self.dock.reglass(&self.cx);
                    self.bar.dirty = true;
                    for s in [
                        &mut self.grid.sheet,
                        &mut self.menu.sheet,
                        &mut self.panel.sheet,
                        &mut self.calendar.sheet,
                        &mut self.settings.sheet,
                        &mut self.live.sheet,
                        &mut self.switcher.sheet,
                    ] {
                        if s.open {
                            s.reglass(&self.cx);
                        }
                    }
                }
                News::Apps(a) => {
                    if self.grid.sheet.open && self.grid.what == What::Apps {
                        self.grid.set(a.clone());
                    }
                    self.finder.set_apps(a)
                }
                News::Downloads(d) => {
                    if self.grid.sheet.open && self.grid.what == What::Downloads {
                        self.grid.set(d);
                    }
                }
                News::Recent(r) => {
                    self.recent = r;
                    if std::mem::take(&mut self.wants_recent) {
                        let mut list = List::default().note("Recent Items").line();
                        for (i, e) in self.recent.iter().enumerate() {
                            list = list.add(RECENT + i, &e.name, false);
                        }
                        if self.recent.is_empty() {
                            list = list.note("Nothing yet");
                        }
                        self.wave_menu(list);
                    }
                }
                News::Files(f) => self.finder.set_files(f),
                News::Status(s) => {
                    self.bar.status = s;
                    self.panel.news(s);
                    self.bar.dirty = true;
                }
            }
        }
    }

    /// Put the windows where they belong.
    fn arrange(&mut self) {
        self.bar.place(&self.cx);
        self.dock.place(&mut self.cx);
    }

    fn look(&mut self) {
        self.cx.look();
        if self.cx.cfg.genie && !self.cx.calm {
            genie::take_over();
        } else {
            genie::give_back();
        }
        self.arrange();
        self.watch_mouse();
        self.settings.refresh(self.bar.login);
    }

    /// Look again at which programs are open and which is in front.
    fn refresh(&mut self) {
        PENDING.store(false, Ordering::Relaxed);
        let front = unsafe { GetForegroundWindow() };
        let mut pid = 0;
        unsafe {
            GetWindowThreadProcessId(front, Some(&mut pid));
        }
        // Our own menus and search do not change which program is in front.
        // Nor does the switcher of Alt+Tab, or a flyout of the taskbar.
        if pid != std::process::id()
            && (front.is_invalid() || apps::is_app_window(front) || apps::is_desktop(front))
        {
            self.behind = (!front.is_invalid()).then_some(front);
            self.follow(pid);
        }
        let active = self.behind;
        let running = apps::running();
        let mine = running.iter().find(|r| active.is_some_and(|a| r.windows.contains(&a)));
        let mine = mine.map(|r| r.windows.clone()).unwrap_or_default();
        self.bar.dirty |= mine.is_empty() != self.bar.windows.is_empty();
        self.bar.windows = mine;
        self.maximised = running
            .iter()
            .flat_map(|r| r.windows.iter().copied())
            .filter(|h| self.is_maximised(*h))
            .collect();
        for h in running.iter().flat_map(|r| r.windows.iter()) {
            self.genie.saw(*h);
            apps::mend(*h);
        }
        self.genie.keep(|h| running.iter().any(|r| r.windows.contains(&h)));
        self.tiles = self.side_by_side();
        if !self.tiles.is_empty() {
            self.refit = self.tiles.clone();
        }
        let whole = !self.maximised.is_empty() || !self.tiles.is_empty();
        self.set_immersive(self.cx.cfg.full_screen && whole);
        self.bar.check_cover(running.iter().flat_map(|r| r.windows.iter().copied()));
        self.dock.update(&mut self.cx, running, active);
        let target = active.and_then(apps::target_of);
        // Explorer without a window is the desktop, and so is nothing at all.
        let explorer = |t: &String| t.to_lowercase().ends_with("\\explorer.exe");
        let name = match target {
            Some(t) if !(self.bar.windows.is_empty() && explorer(&t)) => self.cx.names.get(&t),
            _ => "Desktop".to_string(),
        };
        if self.bar.app != name {
            self.bar.app = name;
            self.bar.dirty = true;
        }
        if (self.cx.cfg.hide_taskbar || self.immersive) && !self.quit {
            taskbar::keep_hidden();
        }
        self.set_fullscreen(active.is_some_and(|h| self.covers_screen(h)));
        if self.fullscreen {
            // A window can leave full screen without telling anyone.
            unsafe {
                SetTimer(Some(self.dock.surf.hwnd), REFRESH, 1000, None);
            }
        }
        if !self.finder.open {
            let used: Vec<String> = self.dock.targets().map(String::from).collect();
            let (grid, row) = (&self.grid, &self.switcher.icons);
            self.cx.keep_icons(|k| used.iter().any(|u| u == k) || grid.uses(k) || row.iter().any(|r| r == k));
        }
    }

    /// Hear when windows of this program move. Only the program in front: asked of all, it
    /// would wake us for every step of the pointer, which counts as an object that moves.
    fn follow(&mut self, pid: u32) {
        if self.followed.1 == pid {
            return;
        }
        unsafe {
            if !self.followed.0.is_invalid() {
                let _ = UnhookWinEvent(self.followed.0);
            }
            let (e, flags) = (EVENT_OBJECT_LOCATIONCHANGE, WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS);
            // Program 0 would mean all of them.
            let hook = (pid != 0).then(|| SetWinEventHook(e, e, None, Some(window_event), pid, 0, flags));
            self.followed = (hook.unwrap_or_default(), pid);
        }
    }

    /// Do windows flow into their icons at the moment?
    fn flows(&self) -> bool {
        self.cx.cfg.genie && !self.cx.calm && !self.fullscreen
    }

    fn focus(&mut self, h: HWND) {
        unsafe {
            if self.flows() && IsIconic(h).as_bool() {
                if let Some(icon) = self.dock.icon_of(&self.cx, h) {
                    // Now, while the click still gives us the right to.
                    let _ = SetForegroundWindow(h);
                    if self.genie.open(h, icon, &[self.dock.surf.hwnd, self.bar.surf.hwnd]) {
                        return;
                    }
                }
            }
        }
        apps::focus(h);
    }

    fn is_maximised(&self, h: HWND) -> bool {
        unsafe {
            let main = MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY);
            IsZoomed(h).as_bool()
                && !IsIconic(h).as_bool()
                && MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST) == main
        }
    }

    /// A key of the app switcher.
    fn switch(&mut self, key: Key) {
        if !self.switcher.going() {
            match key {
                Key::Next | Key::Back => {
                    self.close_sheets();
                    // The order of the windows is the order in which they were used.
                    let own = Some(self.settings.sheet.surf.hwnd).filter(|_| self.settings.sheet.open);
                    self.switcher.begin(&mut self.cx, apps::users(), own);
                    unsafe {
                        SetTimer(Some(self.dock.surf.hwnd), SWITCH, Switcher::wait(), None);
                    }
                }
                Key::Window => {
                    // The one used longest ago comes to the front, so this goes round.
                    let front = unsafe { GetForegroundWindow() };
                    let all = apps::running();
                    let mine = all.iter().find(|r| r.windows.contains(&front));
                    if let Some(last) = mine.and_then(|r| r.windows.last()).filter(|h| **h != front) {
                        switcher::nothing();
                        self.focus(*last);
                    }
                    return;
                }
                _ => return,
            }
        }
        match key {
            Key::Up => self.switcher.window(-1),
            Key::Down => self.switcher.window(1),
            Key::Next => self.switcher.go(1),
            Key::Back => self.switcher.go(-1),
            Key::Cancel => self.switcher.end(),
            Key::Choose => {
                let to = self.switcher.chosen_window();
                self.switcher.end();
                if let Some(h) = to {
                    switcher::nothing();
                    self.focus(h);
                }
            }
            Key::Quit => {
                let all = self.switcher.chosen().map(|r| r.windows.clone()).unwrap_or_default();
                all.into_iter().for_each(apps::close);
                self.switcher.drop_chosen(&mut self.cx);
            }
            Key::Hide => {
                let all = self.switcher.chosen().map(|r| r.windows.clone()).unwrap_or_default();
                all.into_iter().for_each(apps::minimize);
            }
            Key::Window => {}
        }
    }

    /// Show a window growing or shrinking, if it did.
    fn zoomed(&mut self, h: HWND) {
        if self.flows() && self.genie.resized(h, &[self.dock.surf.hwnd, self.bar.surf.hwnd]) {
            self.make_room(h);
        }
    }

    /// A window that comes on stage gets its final size now, unseen behind the stage, and not
    /// in the middle of the movement.
    fn make_room(&mut self, h: HWND) {
        let whole = self.cx.cfg.full_screen && self.is_maximised(h);
        if self.genie.busy() && (whole != self.immersive) {
            self.refresh();
        }
    }

    /// Work that would make a movement stop. It is done when the movement has ended.
    fn can_wait(&self, e: &Event) -> bool {
        self.genie.busy()
            && matches!(
                e,
                Event::Timer(REFRESH | MOVE | FIT | LOOK | CLOCK) | Event::EdgeMoved | Event::Fullscreen
            )
    }

    /// Give the screen to a maximised window, or take our places back.
    fn watch_mouse(&self) {
        let corners = self.cx.cfg.corners.iter().any(|c| *c != Corner::Nothing);
        win::watch_mouse(self.dock.surf.hwnd, self.cx.screen, self.immersive, corners);
    }

    /// A menu under the wave that is not one of the bar's own.
    fn wave_menu(&mut self, list: List) {
        self.bar.open = Some(Part::Logo);
        self.bar.dirty = true;
        self.from_dock = false;
        let (_, at) = self.bar.menu(&self.cx);
        self.menu.open(&mut self.cx, list, at);
    }

    fn set_immersive(&mut self, on: bool) {
        if on == self.immersive {
            return;
        }
        self.immersive = on;
        self.border = 0;
        self.dock.set_immersive(on);
        self.bar.set_immersive(on);
        self.watch_mouse();
        if on {
            taskbar::hide();
        } else if !self.cx.cfg.hide_taskbar {
            taskbar::restore();
        }
        self.arrange();
        unsafe {
            SetTimer(Some(self.dock.surf.hwnd), FIT, 250, None);
        }
    }

    /// Windows makes maximised windows as big as the free space when that changes. Help
    /// those that did not follow.
    fn fit_maximised(&self) {
        let mut work = RECT::default();
        unsafe {
            let p = Some((&raw mut work).cast());
            if SystemParametersInfoW(SPI_GETWORKAREA, 0, p, Default::default()).is_err() {
                return;
            }
        }
        for h in apps::running().into_iter().flat_map(|r| r.windows).filter(|h| self.is_maximised(*h)) {
            let mut r = RECT::default();
            unsafe {
                // Frames of maximised windows hang a few pixels over the space they fill.
                let near = |a: i32, b: i32| (a - b).abs() <= 24;
                if GetWindowRect(h, &mut r).is_ok() && !(near(r.top, work.top) && near(r.bottom, work.bottom))
                {
                    let _ = ShowWindowAsync(h, SW_SHOWMAXIMIZED);
                }
            }
            apps::mend(h);
        }
    }

    /// Windows side by side over the whole screen, as in Split View.
    fn side_by_side(&mut self) -> Vec<HWND> {
        unsafe {
            if !self.immersive {
                let p = Some((&raw mut self.free).cast());
                let _ = SystemParametersInfoW(SPI_GETWORKAREA, 0, p, Default::default());
            }
            // The line between them is being moved, and there may be a gap for a moment.
            if !self.tiles.is_empty() && GetAsyncKeyState(VK_LBUTTON.0 as i32) < 0 {
                SetTimer(Some(self.dock.surf.hwnd), REFRESH, 300, None);
                return self.tiles.clone();
            }
        }
        let all: Vec<HWND> =
            apps::shown().into_iter().filter(|h| unsafe { !IsZoomed(*h).as_bool() }).collect();
        let edges = |r: RECT| [r.left, r.top, r.right, r.bottom];
        let places: Vec<_> = all.iter().map(|h| edges(crate::stage::frame(*h))).collect();
        let slack = (10.0 * self.cx.scale) as i32;
        let row = flow_core::tiles::side_by_side(&places, edges(self.cx.screen), edges(self.free), slack);
        row.into_iter().map(|i| all[i]).collect()
    }

    /// Windows does not do this by itself when the free space changes.
    fn fit_tiles(&mut self) {
        let mut work = RECT::default();
        let p = Some((&raw mut work).cast());
        if unsafe { SystemParametersInfoW(SPI_GETWORKAREA, 0, p, Default::default()) }.is_err() {
            return;
        }
        let near = |a: i32, b: i32| (a - b).abs() <= (10.0 * self.cx.scale) as i32;
        for h in &self.refit {
            let (r, mut outer) = (crate::stage::frame(*h), RECT::default());
            let tall = (near(r.top, self.cx.screen.top) || near(r.top, self.free.top))
                && (near(r.bottom, self.cx.screen.bottom) || near(r.bottom, self.free.bottom));
            unsafe {
                if !tall || IsZoomed(*h).as_bool() || IsIconic(*h).as_bool() {
                    continue;
                }
                let (up, down) = (work.top - r.top, work.bottom - r.bottom);
                if (up != 0 || down != 0) && GetWindowRect(*h, &mut outer).is_ok() {
                    let how = SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS;
                    let (w, tall) = (outer.right - outer.left, outer.bottom - outer.top - up + down);
                    let _ = SetWindowPos(*h, None, outer.left, outer.top + up, w, tall, how);
                }
            }
            apps::mend(*h);
        }
        if self.tiles.is_empty() {
            self.refit.clear();
        }
    }

    /// Is this a video or game over the whole main screen?
    fn covers_screen(&self, h: HWND) -> bool {
        unsafe {
            let mut class = [0u16; 32];
            let n = GetClassNameW(h, &mut class) as usize;
            let desktop = ["Progman", "WorkerW", "#32769"].contains(&win::from_wide(&class[..n]).as_str());
            let mut r = RECT::default();
            let caption = GetWindowLongPtrW(h, GWL_STYLE) as u32 & WS_CAPTION.0 == WS_CAPTION.0;
            !desktop
                && !caption
                && !IsZoomed(h).as_bool()
                && GetWindowRect(h, &mut r).is_ok()
                && r == self.cx.screen
        }
    }

    fn set_fullscreen(&mut self, on: bool) {
        if on == self.fullscreen {
            return;
        }
        self.fullscreen = on;
        if on {
            self.dock.surf.show(false);
            self.bar.surf.show(false);
        } else {
            self.dock.dirty = true;
            self.bar.dirty = true;
        }
    }

    /// The clock moves on; come back when the next minute starts.
    fn tick(&mut self) {
        self.calendar.sheet.dirty = self.calendar.sheet.open;
        self.bar.dirty = true;
        unsafe {
            let t = windows::Win32::System::SystemInformation::GetLocalTime();
            let gone = t.wSecond as u32 * 1000 + t.wMilliseconds as u32;
            SetTimer(Some(self.dock.surf.hwnd), CLOCK, 60_050 - gone.min(59_999), None);
        }
    }

    fn act(&mut self, a: Act) {
        let c = &mut self.cx.cfg;
        match a {
            Act::Search => return self.finder.toggle(&mut self.cx),
            Act::Menu => {
                if self.bar.open == Some(Part::Net) {
                    self.cx.workers.networks();
                }
                let (list, at) = self.bar.menu(&self.cx);
                self.from_dock = false;
                return self.menu.open(&mut self.cx, list, at);
            }
            Act::Controls => {
                self.bar.open = Some(Part::Controls);
                self.bar.dirty = true;
                let y = self.bar.below(&self.cx);
                return self.panel.open(&mut self.cx, y);
            }
            Act::About => return about(),
            Act::Calendar => {
                self.bar.open = Some(Part::Clock);
                self.bar.dirty = true;
                let y = self.bar.below(&self.cx);
                return self.calendar.open(&mut self.cx, y);
            }
            Act::WifiMenu => {
                self.bar.open = Some(Part::Net);
                self.bar.dirty = true;
                return self.act(Act::Menu);
            }
            Act::WifiFlyout => return apps::open("ms-availablenetworks:"),
            Act::WifiSettings => return apps::open("ms-settings:network-wifi"),
            Act::LocationSettings => return apps::open("ms-settings:privacy-location"),
            Act::Explorer => return apps::open("explorer.exe"),
            Act::Downloads => return apps::open(apps::DOWNLOADS),
            Act::Wallpaper => return apps::open("ms-settings:personalization-background"),
            Act::ChooseMark => return self.cx.workers.choose_mark(),
            Act::AutoUpdate => {
                c.auto_update = !c.auto_update;
                if c.auto_update {
                    self.cx.workers.update(false);
                }
            }
            Act::CheckUpdate => return self.cx.workers.update(true),
            Act::FinishUpdate => {
                self.quit = update::start_new();
                return;
            }
            Act::WaveMark => c.mark = Some(WAVE.into()),
            Act::WindowsMark => c.mark = None,
            Act::LookAuto | Act::LookLight | Act::LookDark => {
                c.look = match a {
                    Act::LookAuto => Look::Auto,
                    Act::LookLight => Look::Light,
                    _ => Look::Dark,
                };
                store::save_config(&self.cx.cfg);
                self.settings.refresh(self.bar.login);
                return win::push(Event::Look);
            }
            Act::MotionAuto | Act::MotionOn | Act::MotionOff => {
                c.motion = match a {
                    Act::MotionAuto => Motion::Auto,
                    Act::MotionOn => Motion::On,
                    _ => Motion::Off,
                };
                win::push(Event::Look);
            }
            Act::LiveActivities => {
                c.live = !c.live;
                self.cx.workers.sound(Sound::Live(self.cx.cfg.live));
                self.show_live();
            }
            Act::BatteryPercent => c.battery_percent = !c.battery_percent,
            Act::Corner0 | Act::Corner1 | Act::Corner2 | Act::Corner3 => {
                let i = a as usize - Act::Corner0 as usize;
                c.corners[i] = c.corners[i].next();
                self.watch_mouse();
            }
            Act::MissionControl => {
                let ours = [self.dock.surf.hwnd, self.bar.surf.hwnd];
                return self.mission.open(&self.cx, &ours, None);
            }
            Act::Expose => {
                let ours = [self.dock.surf.hwnd, self.bar.surf.hwnd];
                let mine = self.bar.windows.clone();
                return self.mission.open(&self.cx, &ours, Some(&mine));
            }
            Act::Desktop => return win::press(&[VK_LWIN, VK_D]),
            Act::Notifications => return apps::open("ms-actioncenter:"),
            Act::Store => return apps::open("ms-windows-store:"),
            Act::LogOut => return power("Log out of", "/l"),
            Act::Apps | Act::DownloadsGrid => {
                let what = if a == Act::Apps { What::Apps } else { What::Downloads };
                if self.grid.sheet.open {
                    return self.close_sheets();
                }
                let all = if what == What::Apps { self.finder.apps() } else { Vec::new() };
                match what {
                    What::Apps => self.cx.workers.index(self.cx.cfg.search_files),
                    What::Downloads => self.cx.workers.newest(true),
                }
                let (x, y) = self.dock.spot(&self.cx, what == What::Apps);
                self.dock.held = true;
                return self.grid.open(&mut self.cx, what, all, x, y);
            }
            Act::RecentItems => {
                self.wants_recent = true;
                return self.cx.workers.newest(false);
            }
            Act::ForceQuit => {
                self.force.clear();
                let mut list = List::default().note("Force Quit").line();
                for r in apps::running() {
                    // Explorer is the desktop as well.
                    if r.target.to_lowercase().ends_with("\\explorer.exe") {
                        continue;
                    }
                    self.force.push((self.cx.names.get(&r.target), r.windows[0]));
                }
                // By name, not by last use: the same program is always in the same place.
                self.force.sort_by_key(|(name, _)| name.to_lowercase());
                for (i, (name, _)) in self.force.iter().enumerate() {
                    list = list.add(FORCE + i, name, false);
                }
                if self.force.is_empty() {
                    list = list.note("No programs are open");
                }
                return self.wave_menu(list);
            }
            Act::Settings => return self.settings.open(&mut self.cx, self.bar.login),
            Act::MenuBar => c.menu_bar = !c.menu_bar,
            Act::SearchFiles => {
                c.search_files = !c.search_files;
                if !c.search_files {
                    self.finder.set_files(Vec::new());
                }
            }
            Act::Reset => {
                *c = Config { pins: c.pins.take(), ..Config::default() };
                if !self.immersive {
                    taskbar::restore();
                }
                genie::take_over();
                self.cx.workers.sound(Sound::Live(self.cx.cfg.live));
                win::push(Event::Look);
                self.refresh();
            }
            Act::SystemSettings => return apps::open("ms-settings:"),
            Act::BatterySettings => return apps::open("ms-settings:batterysaver"),
            Act::HideApp => return self.bar.windows.iter().for_each(|h| apps::minimize(*h)),
            Act::HideOthers => {
                let mine = &self.bar.windows;
                let all = apps::running().into_iter().flat_map(|r| r.windows);
                return all.filter(|h| !mine.contains(h)).for_each(apps::minimize);
            }
            Act::QuitApp => return self.bar.windows.iter().for_each(|h| apps::close(*h)),
            Act::Minimize => return self.behind.into_iter().for_each(|h| win::push(Event::Shrink(h))),
            Act::Zoom => return self.behind.into_iter().for_each(apps::zoom),
            Act::LeftHalf | Act::RightHalf => {
                return self.behind.into_iter().for_each(|h| apps::half(h, a == Act::RightHalf));
            }
            Act::Dark => {
                set_dark(!self.cx.dark);
                // The message to everyone may not come back to us.
                return win::push(Event::Look);
            }
            Act::AutoHide => c.auto_hide = !c.auto_hide,
            Act::Genie => {
                c.genie = !c.genie;
                if c.genie {
                    genie::take_over();
                } else {
                    genie::give_back();
                }
            }
            Act::Switcher => {
                c.switcher = !c.switcher;
                switcher::take(c.switcher, self.dock.surf.hwnd);
            }
            Act::FullScreen => {
                c.full_screen = !c.full_screen;
                self.refresh();
            }
            Act::Larger => c.icon_size = (c.icon_size + 8.0).min(ICON_MAX),
            Act::Smaller => c.icon_size = (c.icon_size - 8.0).max(ICON_MIN),
            Act::Magnify => c.magnify = if c.magnify > 1.0 { 1.0 } else { 1.7 },
            Act::Clock24 => c.clock_24h = !c.clock_24h,
            Act::HideTaskbar => {
                c.hide_taskbar = !c.hide_taskbar;
                if c.hide_taskbar || self.immersive {
                    taskbar::hide()
                } else {
                    taskbar::restore()
                }
            }
            Act::Login => {
                c.login = !self.bar.login;
                if c.login {
                    // Task Manager may have switched us off there.
                    unsafe {
                        let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, APPROVED, NAME);
                    }
                }
                self.bar.login = login(Some(c.login));
            }
            Act::EditSettings => {
                if let Some(p) = store::path(store::CONFIG) {
                    apps::run("notepad.exe", &format!("\"{}\"", p.display()));
                }
                return;
            }
            Act::Lock => {
                let _ = unsafe { LockWorkStation() };
                return;
            }
            Act::Sleep => {
                let _ = unsafe { SetSuspendState(false, false, false) };
                return;
            }
            Act::Restart => return power("Restart", "/r"),
            Act::ShutDown => return power("Shut down", "/s"),
            Act::Quit => {
                self.quit = true;
                return;
            }
        }
        store::save_config(&self.cx.cfg);
        self.settings.refresh(self.bar.login);
        self.bar.dirty = true;
        self.arrange();
    }
}

fn about() {
    tell(format!(
        "Windows Flow {VERSION}\n\nA dock, menu bar and search for Windows.\nFree and open source under the GPL, version 3.\n\
         Text is set in Inter, under the SIL Open Font License."
    ));
}

/// A timer is over.
fn ring() {
    std::thread::spawn(|| {
        for _ in 0..3 {
            unsafe {
                let _ = windows::Win32::System::Diagnostics::Debug::MessageBeep(MB_ICONEXCLAMATION);
            }
            std::thread::sleep(Duration::from_millis(900));
        }
    });
}

fn tell(text: String) {
    // On its own thread, so that the dock goes on moving behind it.
    std::thread::spawn(move || {
        let text = wide(&text);
        unsafe {
            MessageBoxW(None, PCWSTR(text.as_ptr()), w!("Windows Flow"), MB_OK | MB_SETFOREGROUND);
        }
    });
}

/// Ask Windows for full speed. It slows down programs that are not in front, to save
/// power, and a dock never is in front. While nothing moves we do nothing at any speed.
fn full_speed() {
    let on = PROCESS_POWER_THROTTLING_STATE {
        Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
        ControlMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
        StateMask: 0,
    };
    unsafe {
        let size = size_of_val(&on) as u32;
        let _ =
            SetProcessInformation(GetCurrentProcess(), ProcessPowerThrottling, (&raw const on).cast(), size);
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
        let _ = DwmEnableMMCSS(true);
    }
}

/// Seconds between two pictures of the screen, if Windows says.
pub fn refresh_period() -> Option<f32> {
    let mut t = DWM_TIMING_INFO { cbSize: size_of::<DWM_TIMING_INFO>() as u32, ..Default::default() };
    let mut per_second = 0;
    unsafe {
        DwmGetCompositionTimingInfo(HWND::default(), &mut t).ok()?;
        QueryPerformanceFrequency(&mut per_second).ok()?;
    }
    let period = t.qpcRefreshPeriod as f32 / per_second as f32;
    (0.003..0.05).contains(&period).then_some(period)
}

/// Switch Windows and its programs between light and dark, as Settings does.
fn set_dark(dark: bool) {
    let light = !dark as u32;
    unsafe {
        for name in [w!("AppsUseLightTheme"), w!("SystemUsesLightTheme")] {
            let _ = RegSetKeyValueW(
                HKEY_CURRENT_USER,
                w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"),
                name,
                REG_DWORD.0,
                Some((&raw const light).cast()),
                4,
            );
        }
        // Everyone who draws has to hear about it, ourselves included.
        let what = w!("ImmersiveColorSet");
        let _ = SendNotifyMessageW(HWND_BROADCAST, WM_SETTINGCHANGE, WPARAM(0), LPARAM(what.0 as isize));
    }
}

/// Ask, then end a program that does not answer any more.
fn force_quit(name: String, h: HWND) {
    let h = h.0 as isize;
    std::thread::spawn(move || {
        let text = wide(&format!("Force {name} to quit? Work that is not saved will be lost."));
        let how = MB_OKCANCEL | MB_DEFBUTTON2 | MB_ICONWARNING | MB_TOPMOST | MB_SETFOREGROUND;
        if unsafe { MessageBoxW(None, PCWSTR(text.as_ptr()), w!("Force Quit"), how) } == IDOK {
            apps::kill(HWND(h as *mut _));
        }
    });
}

fn power(what: &str, flag: &str) {
    let text = wide(&format!("{what} this computer now? Programs may ask you to save your work."));
    let title = wide(what);
    let answer = unsafe {
        MessageBoxW(
            None,
            PCWSTR(text.as_ptr()),
            PCWSTR(title.as_ptr()),
            MB_OKCANCEL | MB_DEFBUTTON2 | MB_ICONQUESTION | MB_TOPMOST | MB_SETFOREGROUND,
        )
    };
    if answer == IDOK {
        // Without /f, so a program with unsaved work can still stop it.
        apps::run("shutdown.exe", &format!("{flag} /t 0"));
    }
}

/// Whether we start with Windows; `set` changes it first.
fn login(set: Option<bool>) -> bool {
    unsafe {
        match set {
            Some(true) => {
                let exe = update::home();
                let line = wide(&format!("\"{}\"", exe.display()));
                let size = line.len() as u32 * 2;
                let _ =
                    RegSetKeyValueW(HKEY_CURRENT_USER, RUN, NAME, REG_SZ.0, Some(line.as_ptr().cast()), size);
            }
            Some(false) => {
                let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, NAME);
            }
            None => {}
        }
        // What Task Manager says about it: an odd number is off.
        let (mut said, mut size) = ([0u8; 12], 12u32);
        let p = Some(said.as_mut_ptr().cast());
        let off =
            RegGetValueW(HKEY_CURRENT_USER, APPROVED, NAME, RRF_RT_REG_BINARY, None, p, Some(&mut size))
                .is_ok()
                && said[0] & 1 == 1;
        !off && RegGetValueW(HKEY_CURRENT_USER, RUN, NAME, RRF_RT_REG_SZ, None, None, None).is_ok()
    }
}
