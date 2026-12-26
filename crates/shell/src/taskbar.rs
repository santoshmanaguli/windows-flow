//! Hiding the Windows taskbar, and above all bringing it back.
//!
//! Before the taskbar is touched, its state is written to a file and a second, tiny copy
//! of this program (the guard) starts waiting for us to end. However we end - crash,
//! Task Manager, a bug - the guard shows the taskbar again.

use crate::store;
use std::{os::windows::process::CommandExt, process::Command};
use windows::{
    core::{w, PCWSTR},
    Win32::{
        Foundation::*,
        System::Threading::*,
        UI::{Shell::*, WindowsAndMessaging::*},
    },
};

const NOTE: &str = "taskbar-hidden";

fn bars() -> Vec<HWND> {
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

/// Hide the taskbar. Does nothing unless a guard is running.
pub fn hide() {
    if !store::exists(NOTE) {
        if !store::write(NOTE, &format!("{} {}", std::process::id(), state(None))) {
            return;
        }
        if !start_guard() {
            store::remove(NOTE);
            return;
        }
        // Auto-hide gives its space back to other windows.
        state(Some(ABS_AUTOHIDE));
    }
    keep_hidden();
}

/// Explorer shows its taskbar again now and then; undo that.
pub fn keep_hidden() {
    for h in bars() {
        unsafe {
            if IsWindowVisible(h).as_bool() {
                let _ = ShowWindowAsync(h, SW_HIDE);
            }
        }
    }
}

/// Show the taskbar as it was. Safe to call at any time, any number of times.
pub fn restore() {
    let Some(note) = store::read(NOTE) else { return };
    let was = note.split_whitespace().nth(1).and_then(|s| s.parse().ok());
    state(Some(was.unwrap_or(ABS_ALWAYSONTOP)));
    show();
    store::remove(NOTE);
}

/// Show the taskbar no matter what.
pub fn show() {
    for h in bars() {
        unsafe {
            let _ = ShowWindowAsync(h, SW_SHOWNA);
        }
    }
}

fn start_guard() -> bool {
    let Ok(me) = std::env::current_exe() else { return false };
    Command::new(me)
        .args(["--guard", &std::process::id().to_string()])
        .creation_flags(CREATE_NO_WINDOW.0)
        .spawn()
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
