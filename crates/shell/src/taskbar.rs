//! Hiding the Windows taskbar, and above all bringing it back.
//!
//! Before the taskbar is touched, its state is written to a file and a second, tiny copy
//! of this program (the guard) starts waiting for us to end. However we end - crash,
//! Task Manager, a bug - the guard shows the taskbar again.

use crate::store;
use std::{
    ffi::c_void,
    os::windows::process::CommandExt,
    process::Command,
    sync::atomic::{AtomicBool, AtomicPtr, Ordering},
};
use windows::{
    core::{w, PCWSTR},
    Win32::{
        Foundation::*,
        System::Threading::*,
        UI::{Shell::*, WindowsAndMessaging::*},
    },
};

const NOTE: &str = "taskbar-hidden";

pub fn bars() -> Vec<HWND> {
    let mut all = Vec::new();
    for class in [w!("Shell_TrayWnd"), w!("Shell_SecondaryTrayWnd")] {
        let mut last = None;
        while let Ok(h) = unsafe { FindWindowExW(None, last, class, PCWSTR::null()) } {
            all.push(h);
            last = Some(h);
        }
    }
    all
}

fn state(set: Option<u32>) -> u32 {
    let mut d = APPBARDATA { cbSize: size_of::<APPBARDATA>() as u32, ..Default::default() };
    unsafe {
        if let Some(s) = set {
            d.hWnd = FindWindowW(w!("Shell_TrayWnd"), None).unwrap_or_default();
            d.lParam = LPARAM(s as isize);
            SHAppBarMessage(ABM_SETSTATE, &mut d);
            return s;
        }
        SHAppBarMessage(ABM_GETSTATE, &mut d) as u32
    }
}

/// Our note exists: the taskbar is ours to hide, and ours to give back.
static HIDING: AtomicBool = AtomicBool::new(false);
/// The main taskbar, to recognise it in events without asking anyone.
static MAIN: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());

/// Hide the taskbar. Does nothing unless a guard is running.
/// Where the taskbar of the main screen is, if it can be seen.
pub fn place() -> Option<RECT> {
    let bar = *bars().first()?;
    let mut r = RECT::default();
    let there = unsafe { IsWindowVisible(bar).as_bool() && GetWindowRect(bar, &mut r).is_ok() };
    (there && !HIDING.load(Ordering::Relaxed)).then_some(r)
}

pub fn hide() {
    if !HIDING.load(Ordering::Relaxed) {
        if !store::write(NOTE, &format!("{} {}", std::process::id(), state(None))) {
            return;
        }
        if !start_guard() {
            store::remove(NOTE);
            return;
        }
        HIDING.store(true, Ordering::Relaxed);
        // Auto-hide gives its space back to other windows.
        state(Some(ABS_AUTOHIDE));
    }
    MAIN.store(bars().first().map_or(std::ptr::null_mut(), |h| h.0), Ordering::Relaxed);
    keep_hidden();
}

/// Explorer restarted: its new taskbar has never heard of us.
pub fn hide_again() {
    if HIDING.load(Ordering::Relaxed) {
        state(Some(ABS_AUTOHIDE));
        hide();
    }
}

pub fn is_bar(h: HWND) -> bool {
    HIDING.load(Ordering::Relaxed) && h.0 == MAIN.load(Ordering::Relaxed)
}

/// Explorer shows its taskbar again now and then, above all when the pointer touches the
/// edge of the screen. So it is hidden and also made clear as air: if it does come, there
/// is nothing to see, and clicks go through it.
pub fn keep_hidden() {
    if !HIDING.load(Ordering::Relaxed) {
        return;
    }
    for h in bars() {
        unsafe {
            clear(h, true);
            if IsWindowVisible(h).as_bool() {
                let _ = ShowWindowAsync(h, SW_HIDE);
            }
        }
    }
}

/// Make a taskbar see-through or solid. Only changes what is not yet so, because every
/// change is an event that would bring us here again.
fn clear(h: HWND, on: bool) {
    unsafe {
        let style = GetWindowLongPtrW(h, GWL_EXSTYLE);
        let layered = WS_EX_LAYERED.0 as isize;
        let through = WS_EX_TRANSPARENT.0 as isize;
        let is_clear = style & layered != 0 && style & through != 0;
        if on && !is_clear {
            SetWindowLongPtrW(h, GWL_EXSTYLE, style | layered | through);
            let _ = SetLayeredWindowAttributes(h, COLORREF(0), 0, LWA_ALPHA);
        } else if !on && is_clear {
            let _ = SetLayeredWindowAttributes(h, COLORREF(0), 255, LWA_ALPHA);
            // Explorer's taskbar is not click-through by itself. The layer may stay: at
            // full strength it looks and works as before.
            SetWindowLongPtrW(h, GWL_EXSTYLE, style & !through);
        }
    }
}

/// Show the taskbar as it was. Safe to call at any time, any number of times.
pub fn restore() {
    HIDING.store(false, Ordering::Relaxed);
    let Some(note) = store::read(NOTE) else { return };
    let was = note.split_whitespace().nth(1).and_then(|s| s.parse().ok());
    state(Some(was.unwrap_or(ABS_ALWAYSONTOP)));
    show();
    store::remove(NOTE);
}

/// Show the taskbar no matter what.
pub fn show() {
    for h in bars() {
        clear(h, false);
        unsafe {
            let _ = ShowWindowAsync(h, SW_SHOWNA);
        }
    }
}

pub fn start_guard() -> bool {
    // One for our whole life is enough, however often the taskbar comes and goes.
    static RUNS: AtomicBool = AtomicBool::new(false);
    if RUNS.load(Ordering::Relaxed) {
        return true;
    }
    Command::new(crate::update::home())
        .args(["--guard", &std::process::id().to_string()])
        .creation_flags(CREATE_NO_WINDOW.0)
        .spawn()
        .inspect(|_| RUNS.store(true, Ordering::Relaxed))
        .is_ok()
}

/// The whole life of the guard process.
pub fn guard(pid: u32) {
    unsafe {
        if let Ok(p) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
            WaitForSingleObject(p, INFINITE);
            let _ = CloseHandle(p);
        }
    }
    crate::genie::give_back_for(pid);
    // A new copy may already have hidden the taskbar again; that one has its own guard.
    let ours = |note: String| note.split_whitespace().next() == Some(&pid.to_string());
    if store::read(NOTE).is_some_and(ours) {
        restore();
    }
}

/// Space at a screen edge that other windows keep clear of.
pub struct Edge {
    hwnd: HWND,
    top: bool,
    held: Option<RECT>,
}

impl Edge {
    pub fn new(hwnd: HWND, top: bool) -> Self {
        Self { hwnd, top, held: None }
    }

    fn data(&self) -> APPBARDATA {
        APPBARDATA {
            cbSize: size_of::<APPBARDATA>() as u32,
            hWnd: self.hwnd,
            uCallbackMessage: crate::win::WM_EDGE,
            uEdge: if self.top { ABE_TOP } else { ABE_BOTTOM },
            ..Default::default()
        }
    }

    /// Reserve `size` pixels and return the strip we got.
    pub fn hold(&mut self, screen: RECT, size: i32) -> RECT {
        let mut d = self.data();
        d.rc = screen;
        unsafe {
            if self.held.is_none() {
                SHAppBarMessage(ABM_NEW, &mut d);
            }
            SHAppBarMessage(ABM_QUERYPOS, &mut d);
            if self.top {
                d.rc.bottom = d.rc.top + size;
            } else {
                d.rc.top = d.rc.bottom - size;
            }
            // Setting the same place again would tell the other bar, which would set its
            // own again, and so on without end.
            if self.held != Some(d.rc) {
                self.held = Some(d.rc);
                SHAppBarMessage(ABM_SETPOS, &mut d);
                self.held = Some(d.rc);
            }
        }
        d.rc
    }

    pub fn release(&mut self) {
        if self.held.take().is_some() {
            unsafe {
                SHAppBarMessage(ABM_REMOVE, &mut self.data());
            }
        }
    }

    /// Explorer restarted and forgot about us.
    pub fn forget(&mut self) {
        self.held = None;
    }
}

impl Drop for Edge {
    fn drop(&mut self) {
        self.release();
    }
}
