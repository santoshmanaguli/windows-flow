//! Windows flow into their dock icon when minimised, and out of it when opened.
//!
//! The compositor (DWM) can show a live, scaled picture of any window inside a window of
//! ours, drawn by the graphics card, also while that window is minimised. One such
//! picture per row of the window, each a little narrower and lower than the last, gives
//! the funnel. No pixel of another program is ever copied or read.
//!
//! Windows has its own minimise animation, which would run at the same time. It is
//! switched off while we run, for this session only, and given back like the taskbar.

use crate::{apps, store, taskbar, win::Surface};
use flow_core::genie::{next_count, opacity, rows, Area, FIRST};
use std::{collections::HashMap, time::Instant};
use windows::{
    core::w,
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        UI::WindowsAndMessaging::*,
    },
};

/// Seconds to go in and to come out.
const IN: f32 = 0.42;
const OUT: f32 = 0.36;
/// More at the same time would only be a mess.
const MOST: usize = 4;

struct Run {
    window: HWND,
    surf: Surface,
    pictures: Vec<isize>,
    /// Size of the picture DWM has of the window.
    source: SIZE,
    from: Area,
    icon: Area,
    /// 0 is the whole window, 1 is inside the icon.
    t: f32,
    opening: bool,
    /// Open, and waiting this long for the real window to show itself.
    waiting: Option<f32>,
    frames: Frames,
}

/// How one animation went.
#[derive(Clone, Copy, Default)]
struct Frames {
    all: u32,
    late: u32,
    /// Milliseconds spent on all of them.
    work: f32,
}

#[derive(Default)]
pub struct Genie {
    runs: Vec<Run>,
    /// Where windows were last seen; a minimised window no longer knows.
    places: HashMap<isize, RECT>,
    /// Rows for the next animation. None until the first one.
    count: Option<usize>,
}

impl Genie {
    /// Remember where this window is.
    pub fn saw(&mut self, h: HWND) {
        let mut r = RECT::default();
        unsafe {
            if !IsIconic(h).as_bool() && GetWindowRect(h, &mut r).is_ok() {
                self.places.insert(h.0 as isize, r);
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
    pub fn close(&mut self, h: HWND, icon: RECT, below: HWND) {
        self.runs.retain(|r| r.window != h);
        self.start(h, icon, below, false);
    }

    /// Bring a minimised window out of its icon. False if it has to come without.
    pub fn open(&mut self, h: HWND, icon: RECT, below: HWND) -> bool {
        // On its way in: turn round.
        if let Some(r) = self.runs.iter_mut().find(|r| r.window == h) {
            r.opening = true;
            return true;
        }
        self.start(h, icon, below, true)
    }

    /// The window came back by another way, as Alt+Tab.
    pub fn came_back(&mut self, h: HWND) {
        self.runs.retain(|r| r.window != h || r.waiting.is_some());
    }

    fn start(&mut self, h: HWND, icon: RECT, below: HWND, opening: bool) -> bool {
        let Some(place) = self.places.get(&(h.0 as isize)).copied().or_else(|| usual_place(h)) else {
            return false;
        };
        if self.runs.len() >= MOST {
            return false;
        }
        let count = *self.count.get_or_insert_with(known_count);
        let Some(mut run) = Run::new(h, place, icon, opening, count) else { return false };
        run.draw();
        unsafe {
            // Under the dock, so that the window ends behind its icon.
            let same = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
            let _ = SetWindowPos(run.surf.hwnd, Some(below), 0, 0, 0, 0, same);
        }
        run.surf.show(true);
        self.runs.push(run);
        true
    }

    /// Move everything forward. Returns true while there is movement.
    pub fn step(&mut self, dt: f32, late: bool) -> bool {
        let alone = self.runs.len() == 1;
        let mut went = None;
        self.runs.retain_mut(|r| {
            let more = r.step(dt, late);
            if !more && alone && r.frames.all > 8 {
                went = Some((r.pictures.len(), r.frames));
            }
            more
        });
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

impl Run {
    fn new(h: HWND, place: RECT, icon: RECT, opening: bool, count: usize) -> Option<Self> {
        let mut surf = Surface::new(w!("Windows Flow Window"), false).ok()?;
        let (w, high) = (place.right - place.left, place.bottom - place.top);
        let first = unsafe { DwmRegisterThumbnail(surf.hwnd, h) }.ok()?;
        let mut pictures = vec![first];
        let source = unsafe { DwmQueryThumbnailSourceSize(first) }.unwrap_or_default();
        store::write(
            "genie-last.txt",
            &format!("opening {opening}, picture {}x{}, window {w}x{high}\n", source.cx, source.cy),
        );
        // A window that was minimised before anyone looked has no picture of its inside.
        let good = source.cx * 2 > w && source.cy * 2 > high && w > 0 && high > 0;
        let begin = Instant::now();
        // A slow computer gets fewer rows rather than a late start.
        while good && pictures.len() < count && begin.elapsed().as_millis() < 6 {
            match unsafe { DwmRegisterThumbnail(surf.hwnd, h) } {
                Ok(p) => pictures.push(p),
                Err(_) => break,
            }
        }
        // The picture leaves out the invisible borders at the sides and the foot.
        let border = ((w - source.cx) / 2).max(0);
        let (left, top) = (place.left + border, place.top);
        let all = RECT {
            left: left.min(icon.left),
            top: top.min(icon.top),
            right: (left + source.cx).max(icon.right),
            bottom: (top + source.cy).max(icon.bottom),
        };
        let area = |l: i32, t: i32, r: i32, b: i32| {
            [l - all.left, t - all.top, r - all.left, b - all.top].map(|v| v as f32)
        };
        let from = area(left, top, left + source.cx, top + source.cy);
        let icon = area(icon.left, icon.top, icon.right, icon.bottom);
        if good {
            // Clear as air, and clicks go through it.
            unsafe {
                let style = GetWindowLongPtrW(surf.hwnd, GWL_EXSTYLE);
                SetWindowLongPtrW(surf.hwnd, GWL_EXSTYLE, style | WS_EX_TRANSPARENT.0 as isize);
            }
            surf.resize(all.right - all.left, all.bottom - all.top);
            surf.present(all.left, all.top, 1.0);
        }
        let t = if opening { 1.0 } else { 0.0 };
        let run = Self {
            window: h,
            surf,
            pictures,
            source,
            from,
            icon,
            t,
            opening,
            waiting: None,
            frames: Frames::default(),
        };
        good.then_some(run)
    }

    /// False when it is over.
    fn step(&mut self, dt: f32, late: bool) -> bool {
        if let Some(t) = &mut self.waiting {
            // The real window needs a moment to paint itself below us.
            *t += dt;
            let there = unsafe { !IsIconic(self.window).as_bool() };
            return *t < if there { 0.06 } else { 0.5 };
        }
        self.t = if self.opening { self.t - dt / OUT } else { self.t + dt / IN }.clamp(0.0, 1.0);
        if !self.opening && self.t >= 1.0 {
            return false;
        }
        let begin = Instant::now();
        self.draw();
        self.frames.all += 1;
        self.frames.late += late as u32;
        self.frames.work += begin.elapsed().as_secs_f32() * 1000.0;
        if self.opening && self.t <= 0.0 {
            apps::focus(self.window);
            self.waiting = Some(0.0);
        }
        true
    }

    fn draw(&mut self) {
        let tall = self.source.cy as f32;
        let opacity = (opacity(self.t) * 255.0) as u8;
        let all = rows(self.from, self.icon, self.t, self.pictures.len());
        for (row, picture) in all.zip(&self.pictures) {
            let [left, top, right, bottom] = row.to.map(|v| v as i32);
            let (a, b) = ((row.from.0 * tall).round() as i32, (row.from.1 * tall).round() as i32);
            let look = DWM_THUMBNAIL_PROPERTIES {
                dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_RECTSOURCE | DWM_TNP_VISIBLE | DWM_TNP_OPACITY,
                rcDestination: RECT { left, top, right, bottom },
                rcSource: RECT { left: 0, top: a, right: self.source.cx, bottom: b.max(a + 1) },
                opacity,
                fVisible: (bottom > top && right > left).into(),
                ..Default::default()
            };
            unsafe {
                let _ = DwmUpdateThumbnailProperties(*picture, &look);
            }
        }
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        for p in &self.pictures {
            unsafe {
                let _ = DwmUnregisterThumbnail(*p);
            }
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
        Some(..=1) => 16,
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
