//! Windows flow into their dock icon when minimised, and out of it when opened; they grow
//! and shrink when maximised and restored.
//!
//! The window is shown as many pictures (see `stage`), one per row, each a little narrower
//! and lower than the last. That gives the funnel.
//!
//! Windows tells us of most of this when it has already happened. So the moving window is
//! shown on a stage that looks like the desktop without it, until it has arrived.
//!
//! Windows has its own animation, which would run at the same time. It is switched off
//! while we run, for this session only, and given back like the taskbar.

use crate::{
    apps,
    mesh::{self, Mesh, Shared},
    stage::{frame, moved, Picture, Stage},
    store, taskbar,
};
use flow_core::genie::{between, next_count, opacity, rows, Area, FIRST};
use std::{
    collections::{HashMap, VecDeque},
    sync::{atomic::Ordering::Relaxed, Arc},
    time::Instant,
};
use windows::Win32::{Foundation::*, Graphics::Gdi::*, UI::WindowsAndMessaging::*};

/// Seconds to go in, to come out, and to change size.
const IN: f32 = 0.42;
const OUT: f32 = 0.36;
const ZOOM: f32 = 0.32;
/// More at the same time would only be a mess.
const MOST: usize = 4;

#[derive(Clone, Copy, PartialEq)]
enum Way {
    /// Into the icon.
    In,
    /// Out of the icon; the real window is opened at the end.
    Out,
    /// Out of the icon; the real window is open already, behind the stage.
    Back,
    /// From one place to another.
    Zoom,
}

struct Run {
    window: HWND,
    stage: Stage,
    pictures: Vec<Picture>,
    /// Size of the picture DWM has of the window.
    source: SIZE,
    from: Area,
    /// The icon, or the new place.
    to: Area,
    /// 0 is the whole window, 1 is inside the icon or at the new place.
    t: f32,
    way: Way,
    /// Rows it would have without the mesh.
    count: usize,
    /// Open, and waiting this long for the real window to show itself.
    waiting: Option<f32>,
    frames: Frames,
    /// The graphics card bends it, on its own thread. We only follow.
    mesh: Option<Arc<Shared>>,
    /// The mesh can be seen, so our own picture is no longer needed.
    taken: bool,
}

impl Drop for Run {
    fn drop(&mut self) {
        if let Some(m) = &self.mesh {
            m.let_go.store(true, Relaxed);
        }
    }
}

/// How one animation went.
#[derive(Clone, Copy, Default)]
struct Frames {
    all: u32,
    late: u32,
    /// Milliseconds spent on all of them.
    work: f32,
    /// Milliseconds before the first one, and the longest time between two.
    start: f32,
    longest: f32,
}

#[derive(Default)]
pub struct Genie {
    runs: Vec<Run>,
    /// Where windows were last seen, with and without their invisible borders. A minimised
    /// window no longer knows.
    places: HashMap<isize, Place>,
    /// How the last ones went, one line each.
    diary: VecDeque<String>,
    /// Rows for the next animation. None until the first one.
    count: Option<usize>,
    /// None: not tried yet. Some(None): not to be used.
    mesh: Option<Option<Mesh>>,
    /// For `--speed`: rows instead of the mesh.
    only_rows: bool,
}

#[derive(Clone, Copy)]
struct Place {
    seen: RECT,
    zoomed: bool,
}

impl Genie {
    /// Use so many rows for the next animation.
    pub fn try_rows(&mut self, count: usize) {
        self.only_rows = count > 0;
        self.count = Some(count.max(flow_core::genie::ENOUGH));
    }

    /// Remember where this window is.
    pub fn saw(&mut self, h: HWND) {
        unsafe {
            if !IsIconic(h).as_bool() && IsWindow(Some(h)).as_bool() {
                let place = Place { seen: frame(h), zoomed: IsZoomed(h).as_bool() };
                self.places.insert(h.0 as isize, place);
            }
        }
    }

    /// Something moved; see where all of them are now.
    pub fn look_again(&mut self) {
        let all: Vec<isize> = self.places.keys().copied().collect();
        all.into_iter().for_each(|h| self.saw(HWND(h as *mut _)));
    }

    /// Forget windows that are gone.
    pub fn keep(&mut self, there: impl Fn(HWND) -> bool) {
        self.places.retain(|h, _| there(HWND(*h as *mut _)));
    }

    /// The window was just minimised. `icon` is where it lives in the dock.
    pub fn close(&mut self, h: HWND, icon: RECT, ours: &[HWND]) {
        // On its way already, when we were the ones who minimised it.
        if self.runs.iter().any(|r| r.window == h && r.way == Way::In) {
            return;
        }
        self.runs.retain(|r| r.window != h);
        self.start(h, Some(icon), ours, Way::In);
    }

    /// Bring a minimised window out of its icon. False if it has to come without.
    pub fn open(&mut self, h: HWND, icon: RECT, ours: &[HWND]) -> bool {
        // On its way in: turn round.
        if let Some(r) = self.runs.iter_mut().find(|r| r.window == h) {
            if r.way == Way::In {
                r.way = Way::Out;
                if let Some(m) = &r.mesh {
                    m.inward.store(false, Relaxed);
                }
            }
            return true;
        }
        self.start(h, Some(icon), ours, Way::Out)
    }

    /// The window came back by another way, as Alt+Tab.
    pub fn came_back(&mut self, h: HWND, icon: Option<RECT>, ours: &[HWND]) {
        if self.runs.iter().any(|r| r.window == h && r.way == Way::Out) {
            return;
        }
        self.runs.retain(|r| r.window != h);
        if icon.is_some() {
            self.start(h, icon, ours, Way::Back);
        }
    }

    /// The window moved, and not by hand. If it was maximised or the opposite, show it growing.
    /// True if there is something to see.
    pub fn resized(&mut self, h: HWND, ours: &[HWND]) -> bool {
        let Some(old) = self.places.get(&(h.0 as isize)).copied() else { return false };
        let now = unsafe { IsZoomed(h).as_bool() && !IsIconic(h).as_bool() };
        if now == old.zoomed || unsafe { IsIconic(h).as_bool() } {
            return false;
        }
        self.saw(h);
        // Pulled off the top by its title: it is in the hand already.
        let mut gui = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
        let held = unsafe { GetGUIThreadInfo(GetWindowThreadProcessId(h, None), &mut gui) }.is_ok()
            && gui.flags.contains(GUI_INMOVESIZE);
        if held {
            return false;
        }
        // `start` begins at the old place.
        !self.runs.iter().any(|r| r.window == h) && self.start(h, Some(old.seen), ours, Way::Zoom)
    }

    /// Get the graphics card ready before the first window needs it.
    pub fn warm(&mut self) {
        if let Some(m) = self.mesh.get_or_insert_with(Mesh::start) {
            m.warm();
        }
    }

    pub fn busy(&self) -> bool {
        !self.runs.is_empty()
    }

    /// For `--speed`: show this window growing from half its size.
    pub fn grow(&mut self, h: HWND, ours: &[HWND]) {
        let r = frame(h);
        let (x, y) = ((r.right - r.left) / 4, (r.bottom - r.top) / 4);
        let small = RECT { left: r.left + x, top: r.top + y, right: r.right - x, bottom: r.bottom - y };
        self.start(h, Some(small), ours, Way::Zoom);
    }

    fn start(&mut self, h: HWND, other: Option<RECT>, ours: &[HWND], way: Way) -> bool {
        let place = self.places.get(&(h.0 as isize)).map(|p| p.seen).or_else(|| usual_place(h));
        let (Some(place), Some(other)) = (place, other) else { return false };
        if self.runs.len() >= MOST {
            return false;
        }
        let count = if way == Way::Zoom { 1 } else { *self.count.get_or_insert_with(known_count) };
        let main = screen_of(&place) == screen_of(&RECT { right: 1, bottom: 1, ..Default::default() });
        // On the main screen, and one at a time.
        let mesh = if way == Way::Zoom || self.only_rows || !main {
            None
        } else {
            self.mesh.get_or_insert_with(Mesh::start).as_mut()
        };
        let free = mesh.as_ref().is_some_and(|m| m.free());
        let Some(mut run) = Run::new(h, place, other, way, if free { 1 } else { count }) else {
            return false;
        };
        run.draw();
        let below = run.stage.show(ours);
        if let Some(m) = mesh.filter(|_| free) {
            let zoomed = place.left <= 0 && place.right >= screen_of(&place).right;
            let round = if zoomed { 0.0 } else { corner(h) };
            run.mesh = m.show(h, place, other, way == Way::In, round, (IN, OUT), below);
            run.count = count;
        }
        self.runs.push(run);
        true
    }

    /// Move everything forward. Returns true while there is movement.
    pub fn step(&mut self, dt: f32, passed: f32, late: bool) -> bool {
        let alone = self.runs.len() == 1;
        let mut went = None;
        let mut ended = false;
        // On a slow computer rather a little longer than in leaps.
        let dt = dt.min(1.0 / 28.0);
        self.runs.retain_mut(|r| {
            if r.frames.all > 0 && r.waiting.is_none() && r.mesh.is_none() {
                r.frames.longest = r.frames.longest.max(passed * 1000.0);
            }
            let more = r.step(dt, late);
            if !more {
                ended = true;
                let f = r.frames;
                let way = match r.way {
                    Way::In => "into the dock",
                    Way::Out => "out of the dock",
                    Way::Back => "back",
                    Way::Zoom => "to a new size",
                };
                let how = if r.mesh.is_some() { "mesh".into() } else { format!("{} rows", r.pictures.len()) };
                self.diary.push_back(format!(
                    "{way:<16} {how:>8}, {:>3} frames, {:>3} late, {:>5.2} ms each, {:>5.1} ms to start, longest {:.0} ms\n",
                    f.all,
                    f.late,
                    f.work / f.all.max(1) as f32,
                    f.start,
                    f.longest
                ));
                if self.diary.len() > 40 {
                    self.diary.pop_front();
                }
            }
            if !more && alone && r.frames.all > 8 && r.way != Way::Zoom && r.mesh.is_none() {
                went = Some((r.pictures.len(), r.frames));
            }
            more
        });
        if ended {
            store::write("animations.txt", &self.diary.iter().map(String::as_str).collect::<String>());
        }
        if let Some((count, f)) = went {
            let n = f.all as f32;
            let next = next_count(count, f.work / n, f.late as f32 / n);
            self.count = Some(next);
            let said = format!(
                "{next}\n{} frames, {} late, {:.2} ms each, {count} rows\n",
                f.all,
                f.late,
                f.work / n
            );
            store::write(COUNT, &said);
        }
        !self.runs.is_empty()
    }
}

fn screen_of(r: &RECT) -> RECT {
    let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    unsafe {
        let _ = GetMonitorInfoW(MonitorFromRect(r, MONITOR_DEFAULTTONEAREST), &mut m);
    }
    m.rcMonitor
}

/// The screen without the taskbar, which would blink if a stage covered it.
fn free_area(mut s: RECT) -> RECT {
    if let Some(b) = taskbar::place() {
        let on_it = b.left >= s.left && b.right <= s.right && b.top < s.bottom && b.bottom > s.top;
        if on_it && b.top > s.top + (s.bottom - s.top) / 2 {
            s.bottom = b.top;
        }
    }
    s
}

impl Run {
    fn new(h: HWND, place: RECT, other: RECT, way: Way, count: usize) -> Option<Self> {
        let begin = Instant::now();
        // As small as it can be. On a little laptop that is what makes it smooth.
        let both = RECT {
            left: place.left.min(other.left),
            top: place.top.min(other.top),
            right: place.right.max(other.right),
            bottom: place.bottom.max(other.bottom),
        };
        let stage = match way {
            Way::In | Way::Out => Stage::clear(both),
            Way::Back | Way::Zoom => {
                let free = free_area(screen_of(&place));
                Stage::desktop(
                    RECT {
                        left: both.left.max(free.left),
                        top: both.top.max(free.top),
                        right: both.right.min(free.right),
                        bottom: both.bottom.min(free.bottom),
                    },
                    h,
                )
            }
        }?;
        let first = Picture::new(stage.surf.hwnd, h)?;
        let source = first.size();
        // A window that was minimised before anyone looked has no picture of its inside.
        let (w, high) = (place.right - place.left, place.bottom - place.top);
        if w <= 0 || high <= 0 || source.cx * 2 < w || source.cy * 2 < high {
            return None;
        }
        let mut pictures = vec![first];
        // A slow computer gets fewer rows rather than a late start.
        let first = Instant::now();
        while pictures.len() < count
            && (pictures.len() < count.min(flow_core::genie::ENOUGH) || first.elapsed().as_millis() < 8)
        {
            pictures.push(Picture::new(stage.surf.hwnd, h)?);
        }
        let area = |r: RECT| {
            let r = moved(r, -stage.area.left, -stage.area.top);
            [r.left as f32, r.top as f32, r.right as f32, r.bottom as f32]
        };
        let (from, to) =
            if way == Way::Zoom { (area(other), area(place)) } else { (area(place), area(other)) };
        let t = if matches!(way, Way::In | Way::Zoom) { 0.0 } else { 1.0 };
        let frames = Frames { start: begin.elapsed().as_secs_f32() * 1000.0, ..Default::default() };
        Some(Self {
            window: h,
            stage,
            pictures,
            source,
            from,
            to,
            t,
            way,
            waiting: None,
            frames,
            mesh: None,
            taken: false,
            count,
        })
    }

    /// False when it is over.
    fn step(&mut self, dt: f32, late: bool) -> bool {
        if let Some(t) = &mut self.waiting {
            // The real window needs a moment to paint itself below us.
            *t += dt;
            let there = unsafe { !IsIconic(self.window).as_bool() };
            return *t < if there { 0.06 } else { 0.5 };
        }
        if let Some(m) = self.mesh.clone() {
            match m.state.load(Relaxed) {
                // Our picture stands still meanwhile: the window in its place, or nothing yet.
                mesh::GETTING_READY => return true,
                mesh::FAILED => {
                    self.mesh = None;
                    while self.pictures.len() < self.count {
                        let Some(p) = Picture::new(self.stage.surf.hwnd, self.window) else { break };
                        self.pictures.push(p);
                    }
                }
                state => {
                    if !self.taken {
                        self.taken = true;
                        self.pictures[0].put(RECT::default(), None, 0.0);
                    }
                    self.t = m.t();
                    let ms = |v: &std::sync::atomic::AtomicU32| v.load(Relaxed) as f32 / 1000.0;
                    self.frames = Frames {
                        all: m.frames.load(Relaxed),
                        late: m.late.load(Relaxed),
                        work: 0.0,
                        start: ms(&m.start),
                        longest: ms(&m.longest),
                    };
                    return match (state, self.way) {
                        (mesh::OVER, _) => false,
                        (mesh::ARRIVED, Way::Back) => false,
                        (mesh::ARRIVED, _) => {
                            apps::focus(self.window);
                            self.waiting = Some(0.0);
                            true
                        }
                        _ => true,
                    };
                }
            }
        }
        self.t = match self.way {
            Way::In => self.t + dt / IN,
            Way::Zoom => self.t + dt / ZOOM,
            Way::Out | Way::Back => self.t - dt / OUT,
        }
        .clamp(0.0, 1.0);
        match self.way {
            Way::In | Way::Zoom if self.t >= 1.0 => return false,
            Way::Back if self.t <= 0.0 => return false,
            _ => {}
        }
        if self.way == Way::Zoom {
            // The dock and the bar may still be making room for it.
            let r = moved(frame(self.window), -self.stage.area.left, -self.stage.area.top);
            self.to = [r.left, r.top, r.right, r.bottom].map(|v| v as f32);
        }
        let begin = Instant::now();
        self.draw();
        self.frames.all += 1;
        // The first pictures are late on many computers, however few rows there are.
        self.frames.late += (late && self.frames.all > 3) as u32;
        self.frames.work += begin.elapsed().as_secs_f32() * 1000.0;
        if self.way == Way::Out && self.t <= 0.0 {
            apps::focus(self.window);
            self.waiting = Some(0.0);
        }
        true
    }

    fn draw(&mut self) {
        let rect = |a: Area| {
            let [left, top, right, bottom] = a.map(|v| v as i32);
            RECT { left, top, right, bottom }
        };
        if self.way == Way::Zoom {
            return self.pictures[0].put(rect(between(self.from, self.to, self.t)), None, 1.0);
        }
        let tall = self.source.cy as f32;
        let opacity = opacity(self.t);
        for (row, picture) in rows(self.from, self.to, self.t, self.pictures.len()).iter().zip(&self.pictures)
        {
            let (a, b) = ((row.from.0 * tall).round() as i32, (row.from.1 * tall).round() as i32);
            let part = RECT { left: 0, top: a, right: self.source.cx, bottom: b.max(a + 1) };
            picture.put(rect(row.to), Some(part), opacity);
        }
    }
}

/// How round Windows makes the corners of this window, in pixels.
fn corner(h: HWND) -> f32 {
    use windows::Win32::{Graphics::Dwm::*, UI::HiDpi::GetDpiForWindow};
    let mut how = DWMWCP_DEFAULT;
    unsafe {
        let size = size_of_val(&how) as u32;
        // Windows 10 does not know the question, and has no round corners.
        if DwmGetWindowAttribute(h, DWMWA_WINDOW_CORNER_PREFERENCE, (&raw mut how).cast(), size).is_err() {
            return 0.0;
        }
        let f = GetDpiForWindow(h).max(96) as f32 / 96.0;
        match how {
            DWMWCP_DONOTROUND => 0.0,
            DWMWCP_ROUNDSMALL => 4.0 * f,
            _ => 8.0 * f,
        }
    }
}

/// Where a minimised window we never saw open will come back.
fn usual_place(h: HWND) -> Option<RECT> {
    let mut p = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
    let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    unsafe {
        GetWindowPlacement(h, &mut p).ok()?;
        let monitor = MonitorFromRect(&p.rcNormalPosition, MONITOR_DEFAULTTONEAREST);
        GetMonitorInfoW(monitor, &mut m).ok().ok()?;
    }
    if p.flags.contains(WPF_RESTORETOMAXIMIZED) {
        return Some(m.rcWork);
    }
    // Counted from the free space, not from the corner of the screen.
    let (x, y) = (m.rcWork.left - m.rcMonitor.left, m.rcWork.top - m.rcMonitor.top);
    let r = p.rcNormalPosition;
    Some(RECT { left: r.left + x, top: r.top + y, right: r.right + x, bottom: r.bottom + y })
}

/// How many rows this computer manages, and how the last animation went.
const COUNT: &str = "genie.txt";

fn known_count() -> usize {
    let known = store::read(COUNT).and_then(|s| s.lines().next()?.trim().parse().ok());
    match known {
        // Too slow last time, but perhaps only because of something else. Try the smallest again.
        Some(..=1) => flow_core::genie::ENOUGH,
        Some(n) => n.min(flow_core::genie::MOST),
        None => FIRST,
    }
}

const NOTE: &str = "animation-off";

fn system_animation(set: Option<bool>) -> bool {
    let mut a = ANIMATIONINFO { cbSize: size_of::<ANIMATIONINFO>() as u32, iMinAnimate: 0 };
    unsafe {
        let p = Some((&raw mut a).cast());
        if let Some(on) = set {
            a.iMinAnimate = on as i32;
            // Not written to the user's settings: signing out would undo it as well.
            let _ = SystemParametersInfoW(SPI_SETANIMATION, a.cbSize, p, SPIF_SENDCHANGE);
            return on;
        }
        SystemParametersInfoW(SPI_GETANIMATION, a.cbSize, p, Default::default()).is_ok() && a.iMinAnimate != 0
    }
}

/// Switch the minimise animation of Windows off, if it is on and a guard is running.
pub fn take_over() {
    if system_animation(None) && store::write(NOTE, &std::process::id().to_string()) {
        if taskbar::start_guard() {
            // Tells every window, and a stuck one must not hold us up.
            std::thread::spawn(|| system_animation(Some(false)));
        } else {
            store::remove(NOTE);
        }
    }
}

/// Give Windows its animation back, if it was us who took it.
pub fn give_back() {
    if store::read(NOTE).is_some() {
        system_animation(Some(true));
        store::remove(NOTE);
    }
}

/// For the guard: only what process `pid` took.
pub fn give_back_for(pid: u32) {
    if store::read(NOTE).is_some_and(|n| n.trim() == pid.to_string()) {
        give_back();
    }
}
