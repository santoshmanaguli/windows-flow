//! Windows made of pixels we paint ourselves.
//!
//! The window procedure only writes down what happened. The main loop reads the list
//! and acts, so code never runs in the middle of other code, even while a menu or a
//! message box is open.

use std::{cell::RefCell, collections::VecDeque, ffi::c_void};
use taranga_paint::Canvas;
use windows::{
    core::{w, Result, PCWSTR},
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Input::KeyboardAndMouse::{TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT},
            WindowsAndMessaging::*,
        },
    },
};

pub const CLASS: PCWSTR = w!("TarangaWindow");
/// A worker thread has news.
pub const WM_WAKE: u32 = WM_APP + 1;
/// The system has news about space at the screen edges.
pub const WM_EDGE: u32 = WM_APP + 2;
/// Another copy asks this one to quit.
pub const WM_ASK_QUIT: u32 = WM_APP + 3;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    Move(HWND, i32, i32),
    Leave(HWND),
    Click(HWND, i32, i32),
    Menu(HWND, i32, i32),
    /// Middle click: a new window.
    Middle(HWND, i32, i32),
    Wheel(HWND, i32),
    Key(u16),
    Char(char),
    Blur(HWND),
    Hotkey,
    Timer(usize),
    Wake,
    EdgeMoved,
    Fullscreen,
    Display,
    Look,
    TaskbarCreated,
    Quit,
}

thread_local! {
    static EVENTS: RefCell<VecDeque<Event>> = const { RefCell::new(VecDeque::new()) };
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
        WM_KILLFOCUS => push(Event::Blur(h)),
        WM_HOTKEY => push(Event::Hotkey),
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
        WM_ASK_QUIT | WM_CLOSE => push(Event::Quit),
        WM_ENDSESSION if wp.0 != 0 => crate::taskbar::restore(),
        WM_SETCURSOR => {
            let _ = SetCursor(LoadCursorW(None, IDC_ARROW).ok());
            return LRESULT(1);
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
        let mut style = WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST;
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

pub fn from_wide(s: &[u16]) -> String {
    let end = s.iter().position(|&c| c == 0).unwrap_or(s.len());
    String::from_utf16_lossy(&s[..end])
}

/// A plain Windows menu. Entries with an empty text are separators.
pub struct Popup(HMENU);

impl Popup {
    pub fn new() -> Option<Self> {
        unsafe { CreatePopupMenu().ok().map(Self) }
    }
    pub fn add(&self, id: usize, text: &str, ticked: bool) -> &Self {
        let mut flags = if text.is_empty() { MF_SEPARATOR } else { MF_STRING };
        if ticked {
            flags |= MF_CHECKED;
        }
        let text = wide(&text.replace('&', "&&"));
        unsafe {
            let _ = AppendMenuW(self.0, flags, id, PCWSTR(text.as_ptr()));
        }
        self
    }
    /// Show it and wait; 0 means nothing was chosen.
    pub fn ask(&self, owner: HWND, x: i32, y: i32, above: bool) -> usize {
        let align = if above { TPM_BOTTOMALIGN } else { TPM_TOPALIGN };
        unsafe {
            // Without this the menu would not close on a click elsewhere.
            let _ = SetForegroundWindow(owner);
            let flags = TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON | align;
            let id = TrackPopupMenu(self.0, flags, x, y, None, owner, None);
            let _ = PostMessageW(Some(owner), WM_NULL, WPARAM(0), LPARAM(0));
            id.0 as usize
        }
    }
}

impl Drop for Popup {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyMenu(self.0);
        }
    }
}
