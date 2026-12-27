//! Windows made of pixels we paint ourselves.
//!
//! The window procedure only writes down what happened. The main loop reads the list
//! and acts, so code never runs in the middle of other code, even while a menu or a
//! message box is open.

use flow_paint::Canvas;
use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    ffi::c_void,
};
use windows::{
    core::{w, Result, PCWSTR},
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Input::{
                KeyboardAndMouse::*, RegisterRawInputDevices, RAWINPUTDEVICE, RIDEV_INPUTSINK, RIDEV_REMOVE,
            },
            WindowsAndMessaging::*,
        },
    },
};

pub const CLASS: PCWSTR = w!("WindowsFlowWindow");
/// A worker thread has news.
pub const WM_WAKE: u32 = WM_APP + 1;
/// The system has news about space at the screen edges.
pub const WM_EDGE: u32 = WM_APP + 2;
/// Another copy asks this one to quit.
pub const WM_ASK_QUIT: u32 = WM_APP + 3;
/// A key for the switcher.
pub const WM_SWITCH: u32 = WM_APP + 4;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    Move(HWND, i32, i32),
    Leave(HWND),
    Down(HWND, i32, i32),
    Click(HWND, i32, i32),
    Menu(HWND, i32, i32),
    /// Middle click: a new window.
    Middle(HWND, i32, i32),
    Wheel(HWND, i32),
    Key(u16),
    Char(char),
    Blur(HWND),
    /// While watched: the pointer came to the top (1) or bottom (2) of the screen, or
    /// left both (0).
    Border(u8),
    /// The pointer is in this corner of the screen, or in none.
    Corner(Option<usize>),
    /// The program of this window asks for attention.
    Attention(HWND),
    /// Alt+F4 on one of ours.
    Close(HWND),
    /// This window was maximised, or no longer is.
    Zoomed(HWND),
    /// Minimise this window.
    Shrink(HWND),
    /// This window was minimised.
    Minimised(HWND),
    /// Fingers on the touchpad or the screen move all windows: true when Windows begins to
    /// show that, false when it has ended.
    Fingers(bool),
    /// Explorer is about to bring windows back.
    Expect,
    /// This window is back from being minimised.
    Restored(HWND),
    /// Bring this window to the front, out of its icon if it is there.
    Focus(HWND),
    Hotkey(i32),
    /// Do this, chosen where only the dock knows of it.
    Act(crate::cx::Act),
    /// Start a timer of so many seconds.
    Countdown(u32),
    /// Show all windows of the program that this one belongs to.
    Expose(HWND),
    Timer(usize),
    Wake,
    Switch(usize),
    EdgeMoved,
    Fullscreen,
    Display,
    Look,
    TaskbarCreated,
    Quit,
}

thread_local! {
    static WATCH: RefCell<Watch> = RefCell::default();
    static RESIZING: Cell<bool> = const { Cell::new(false) };
    static EVENTS: RefCell<VecDeque<Event>> = const { RefCell::new(VecDeque::new()) };
    static SHELL_HOOK: u32 = unsafe { RegisterWindowMessageW(w!("SHELLHOOK")) };
    static TASKBAR_CREATED: u32 = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };
}

pub fn push(e: Event) {
    EVENTS.with_borrow_mut(|q| {
        // Only the latest pointer position matters.
        if let (Event::Move(a, ..), Some(last @ Event::Move(..))) = (e, q.back_mut()) {
            if matches!(*last, Event::Move(b, ..) if a == b) {
                *last = e;
                return;
            }
        }
        q.push_back(e);
    });
}

/// Timer: the mouse has stopped.
const STILL: usize = 100;

#[derive(Clone, Copy, Default)]
struct Watch {
    screen: RECT,
    borders: bool,
    corners: bool,
    border: u8,
    corner: Option<usize>,
}

fn check_border() {
    WATCH.with_borrow_mut(|w| {
        let mut p = POINT::default();
        let _ = unsafe { GetCursorPos(&mut p) };
        let s = w.screen;
        if w.borders {
            let now = if p.y <= s.top { 1 } else { 2 * (p.y >= s.bottom - 2) as u8 };
            if now != w.border {
                w.border = now;
                push(Event::Border(now));
            }
        }
        if w.corners {
            let (left, right) = (p.x <= s.left, p.x >= s.right - 1);
            let (top, bottom) = (p.y <= s.top, p.y >= s.bottom - 1);
            let now = ((left || right) && (top || bottom)).then_some(bottom as usize * 2 + right as usize);
            if now != w.corner {
                w.corner = now;
                push(Event::Corner(now));
            }
        }
    });
}

/// Tell of the pointer at the borders or in the corners of `screen`, whichever window it is
/// over. No window of ours lies there, so everything stays clickable. Costs a wake-up for
/// every step of the mouse, so only while it is needed.
pub fn watch_mouse(hwnd: HWND, screen: RECT, borders: bool, corners: bool) {
    let old = WATCH.with_borrow(|w| *w);
    let on = borders || corners;
    WATCH.set(Watch {
        screen,
        borders,
        corners,
        border: if borders { old.border } else { 0 },
        corner: old.corner,
    });
    if on == (old.borders || old.corners) {
        return;
    }
    let mouse = RAWINPUTDEVICE {
        usUsagePage: 1,
        usUsage: 2,
        dwFlags: if on { RIDEV_INPUTSINK } else { RIDEV_REMOVE },
        hwndTarget: if on { hwnd } else { HWND::default() },
    };
    unsafe {
        let _ = RegisterRawInputDevices(&[mouse], size_of::<RAWINPUTDEVICE>() as u32);
    }
}

/// Press these keys together, for things only Windows' own shortcuts can do.
pub fn press(keys: &[VIRTUAL_KEY]) {
    let key = |k: VIRTUAL_KEY, up: bool| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: k,
                dwFlags: if up { KEYEVENTF_KEYUP } else { Default::default() },
                ..Default::default()
            },
        },
    };
    let down = keys.iter().map(|k| key(*k, false));
    let all: Vec<INPUT> = down.chain(keys.iter().rev().map(|k| key(*k, true))).collect();
    unsafe {
        SendInput(&all, size_of::<INPUT>() as i32);
    }
}

/// Show the up-and-down arrow instead of the ordinary pointer.
pub fn resize_cursor(on: bool) {
    if RESIZING.replace(on) != on {
        unsafe {
            let _ = SetCursor(LoadCursorW(None, if on { IDC_SIZENS } else { IDC_ARROW }).ok());
        }
    }
}

pub fn next() -> Option<Event> {
    EVENTS.with_borrow_mut(|q| q.pop_front())
}

unsafe extern "system" fn procedure(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let x = lp.0 as i16 as i32;
    let y = (lp.0 >> 16) as i16 as i32;
    match msg {
        WM_MOUSEMOVE => {
            let mut t = TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: h,
                dwHoverTime: 0,
            };
            let _ = TrackMouseEvent(&mut t);
            push(Event::Move(h, x, y));
        }
        // WM_MOUSELEAVE lives with the common controls.
        0x02A3 => push(Event::Leave(h)),
        WM_LBUTTONDOWN => push(Event::Down(h, x, y)),
        WM_LBUTTONUP => push(Event::Click(h, x, y)),
        WM_RBUTTONUP => push(Event::Menu(h, x, y)),
        WM_MBUTTONUP => push(Event::Middle(h, x, y)),
        WM_MOUSEWHEEL => push(Event::Wheel(h, (wp.0 >> 16) as i16 as i32)),
        WM_KEYDOWN | WM_SYSKEYDOWN if wp.0 as u32 != 0x12 => push(Event::Key(wp.0 as u16)),
        // Letting go of Alt after Alt+Space must not open a window menu.
        WM_SYSKEYUP | WM_SYSCHAR => {}
        WM_SYSCOMMAND if wp.0 as u32 & 0xfff0 == SC_KEYMENU => {}
        WM_POWERBROADCAST | WM_TIMECHANGE => push(Event::Timer(crate::app::CLOCK)),
        WM_CHAR => {
            // Characters outside the basic plane arrive in two halves.
            thread_local!(static HIGH: RefCell<u16> = const { RefCell::new(0) });
            let unit = wp.0 as u16;
            if (0xD800..0xDC00).contains(&unit) {
                HIGH.set(unit);
            } else {
                let units = [HIGH.replace(0), unit];
                let from = (units[0] == 0) as usize;
                for c in char::decode_utf16(units[from..].iter().copied()).flatten() {
                    push(Event::Char(c));
                }
            }
        }
        WM_INPUT => {
            check_border();
            // The message can be ahead of the pointer. Look again when it has stopped.
            SetTimer(Some(h), STILL, 40, None);
            // Windows wants to clean up after these itself.
            return DefWindowProcW(h, msg, wp, lp);
        }
        WM_KILLFOCUS => push(Event::Blur(h)),
        WM_HOTKEY => push(Event::Hotkey(wp.0 as i32)),
        WM_TIMER if wp.0 == STILL => {
            let _ = KillTimer(Some(h), STILL);
            check_border();
        }
        WM_TIMER => push(Event::Timer(wp.0)),
        WM_WAKE => push(Event::Wake),
        WM_EDGE => match wp.0 as u32 {
            1 => push(Event::EdgeMoved),
            2 => push(Event::Fullscreen),
            _ => {}
        },
        WM_MOUSEACTIVATE => {
            let never = GetWindowLongPtrW(h, GWL_EXSTYLE) as u32 & WS_EX_NOACTIVATE.0 != 0;
            return LRESULT(if never { MA_NOACTIVATE } else { MA_ACTIVATE } as isize);
        }
        WM_DISPLAYCHANGE | WM_DPICHANGED => push(Event::Display),
        // Our own bars change the work area; that is not a new look.
        WM_SETTINGCHANGE if wp.0 as u32 == SPI_SETWORKAREA.0 => push(Event::EdgeMoved),
        WM_SETTINGCHANGE => push(Event::Look),
        WM_CLOSE => push(Event::Close(h)),
        WM_ASK_QUIT => push(Event::Quit),
        WM_SWITCH => push(Event::Switch(wp.0)),
        WM_ENDSESSION if wp.0 != 0 => crate::taskbar::restore(),
        WM_SETCURSOR => {
            let _ = SetCursor(LoadCursorW(None, if RESIZING.get() { IDC_SIZENS } else { IDC_ARROW }).ok());
            return LRESULT(1);
        }
        _ if msg == SHELL_HOOK.with(|m| *m) => {
            // HSHELL_FLASH
            if wp.0 == 0x8006 {
                push(Event::Attention(HWND(lp.0 as *mut _)));
            }
        }
        _ if msg == TASKBAR_CREATED.with(|m| *m) => push(Event::TaskbarCreated),
        _ => return DefWindowProcW(h, msg, wp, lp),
    }
    LRESULT(0)
}

pub fn register() -> Result<()> {
    unsafe {
        let class = WNDCLASSW {
            lpfnWndProc: Some(procedure),
            hInstance: GetModuleHandleW(None)?.into(),
            lpszClassName: CLASS,
            ..Default::default()
        };
        if RegisterClassW(&class) == 0 {
            return Err(windows::core::Error::from_thread());
        }
    }
    Ok(())
}

/// A see-through window and the memory it shows.
pub struct Surface {
    pub hwnd: HWND,
    dc: HDC,
    bitmap: HBITMAP,
    bits: *mut u32,
    pub w: i32,
    pub h: i32,
    pub visible: bool,
}

impl Surface {
    /// `focusable` windows take the keyboard when shown; others never do.
    pub fn new(title: PCWSTR, focusable: bool) -> Result<Self> {
        Self::with(title, focusable, Default::default())
    }

    /// A window without a picture of its own, for a stage. An ordinary one as big as the
    /// screen would first send eight megabytes of nothing to the graphics card, which a
    /// small laptop needs several frames for.
    pub fn bare(title: PCWSTR, focusable: bool, area: RECT) -> Result<Self> {
        let s = Self::with(title, focusable, WS_EX_NOREDIRECTIONBITMAP)?;
        let (w, h) = (area.right - area.left, area.bottom - area.top);
        unsafe {
            let _ = SetLayeredWindowAttributes(s.hwnd, COLORREF(0), 255, LWA_ALPHA);
            let _ = SetWindowPos(s.hwnd, None, area.left, area.top, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
        }
        Ok(s)
    }

    fn with(title: PCWSTR, focusable: bool, more: WINDOW_EX_STYLE) -> Result<Self> {
        let mut style = WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | more;
        if !focusable {
            style |= WS_EX_NOACTIVATE;
        }
        unsafe {
            let module = GetModuleHandleW(None)?;
            let hwnd = CreateWindowExW(
                style,
                CLASS,
                title,
                WS_POPUP,
                0,
                0,
                1,
                1,
                None,
                None,
                Some(module.into()),
                None,
            )?;
            let dc = CreateCompatibleDC(None);
            Ok(Self {
                hwnd,
                dc,
                bitmap: HBITMAP::default(),
                bits: std::ptr::null_mut(),
                w: 0,
                h: 0,
                visible: false,
            })
        }
    }

    /// Be a window like those of other programs: others can cover it, and Alt+Tab knows it.
    pub fn as_program(&self) {
        unsafe {
            let style = GetWindowLongPtrW(self.hwnd, GWL_EXSTYLE) as u32;
            let style = style & !WS_EX_TOOLWINDOW.0 | WS_EX_APPWINDOW.0;
            SetWindowLongPtrW(self.hwnd, GWL_EXSTYLE, style as isize);
            let same = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
            let _ = SetWindowPos(self.hwnd, Some(HWND_NOTOPMOST), 0, 0, 0, 0, same);
            if let Ok(module) = GetModuleHandleW(None) {
                // The number winresource gives the program icon.
                if let Ok(icon) = LoadIconW(Some(module.into()), PCWSTR(1 as *const u16)) {
                    for size in [ICON_SMALL, ICON_BIG] {
                        let _ = SendMessageW(
                            self.hwnd,
                            WM_SETICON,
                            Some(WPARAM(size as usize)),
                            Some(LPARAM(icon.0 as isize)),
                        );
                    }
                }
            }
        }
    }

    pub fn resize(&mut self, w: i32, h: i32) {
        let (w, h) = (w.clamp(1, 16384), h.clamp(1, 4096));
        if (w, h) == (self.w, self.h) {
            return;
        }
        let info = BITMAPINFO {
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
        unsafe {
            let mut bits: *mut c_void = std::ptr::null_mut();
            let made = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0);
            let Ok(bitmap) = made else { return };
            SelectObject(self.dc, bitmap.into());
            if !self.bitmap.is_invalid() {
                let _ = DeleteObject(self.bitmap.into());
            }
            (self.bitmap, self.bits, self.w, self.h) = (bitmap, bits.cast(), w, h);
        }
    }

    pub fn canvas(&mut self) -> Canvas<'_> {
        if self.bits.is_null() {
            return Canvas::new(&mut [], 0, 0);
        }
        // SAFETY: `bits` points at w * h pixels owned by `bitmap`, which lives until the
        // next resize or drop; both need `&mut self`. GdiFlush ends any pending drawing.
        let px = unsafe {
            let _ = GdiFlush();
            std::slice::from_raw_parts_mut(self.bits, (self.w * self.h) as usize)
        };
        Canvas::new(px, self.w, self.h)
    }

    /// Put what was painted on the screen with its top left corner at `x`, `y`.
    pub fn present(&mut self, x: i32, y: i32, opacity: f32) {
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: (opacity.clamp(0.0, 1.0) * 255.0) as u8,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        unsafe {
            let _ = UpdateLayeredWindow(
                self.hwnd,
                None,
                Some(&POINT { x, y }),
                Some(&SIZE { cx: self.w, cy: self.h }),
                Some(self.dc),
                Some(&POINT::default()),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            );
        }
    }

    /// The same picture as before, in another place or strength. Costs next to nothing.
    pub fn fade(&self, x: i32, y: i32, opacity: f32) {
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: (opacity.clamp(0.0, 1.0) * 255.0) as u8,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        unsafe {
            let at = POINT { x, y };
            let _ = UpdateLayeredWindow(
                self.hwnd,
                None,
                Some(&at),
                None,
                None,
                None,
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            );
        }
    }

    pub fn show(&mut self, on: bool) {
        if on != self.visible {
            self.visible = on;
            unsafe {
                let _ = ShowWindow(self.hwnd, if on { SW_SHOWNOACTIVATE } else { SW_HIDE });
            }
        }
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.hwnd);
            let _ = DeleteDC(self.dc);
            let _ = DeleteObject(self.bitmap.into());
        }
    }
}

/// Text for Windows: UTF-16 with a closing zero.
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

pub fn wide_path(p: &std::path::Path) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    p.as_os_str().encode_wide().chain([0]).collect()
}

pub fn from_wide(s: &[u16]) -> String {
    let end = s.iter().position(|&c| c == 0).unwrap_or(s.len());
    String::from_utf16_lossy(&s[..end])
}
