//! Live pictures of windows on a stage of our own.
//!
//! The compositor (DWM) shows a scaled picture of any window inside a window of ours, drawn
//! by the graphics card, also while that window is minimised. No pixel of another program
//! is ever copied or read. Animations and Mission Control are made of such pictures.

use crate::{apps, taskbar, win::Surface};
use windows::{
    core::{w, PCWSTR},
    Win32::{Foundation::*, Graphics::Dwm::*, UI::WindowsAndMessaging::*},
};

/// The picture of one window. Later ones lie above earlier ones.
pub struct Picture(isize);

impl Picture {
    pub fn new(host: HWND, of: HWND) -> Option<Self> {
        unsafe { DwmRegisterThumbnail(host, of) }.ok().map(Self)
    }

    pub fn size(&self) -> SIZE {
        unsafe { DwmQueryThumbnailSourceSize(self.0) }.unwrap_or_default()
    }

    /// Show it, or only `part` of it, in this place of the stage.
    pub fn put(&self, to: RECT, part: Option<RECT>, opacity: f32) {
        let mut look = DWM_THUMBNAIL_PROPERTIES {
            dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_VISIBLE | DWM_TNP_OPACITY,
            rcDestination: to,
            opacity: (opacity.clamp(0.0, 1.0) * 255.0) as u8,
            fVisible: (to.bottom > to.top && to.right > to.left).into(),
            ..Default::default()
        };
        if let Some(p) = part {
            look.dwFlags |= DWM_TNP_RECTSOURCE;
            look.rcSource = p;
        }
        unsafe {
            let _ = DwmUpdateThumbnailProperties(self.0, &look);
        }
    }
}

impl Drop for Picture {
    fn drop(&mut self) {
        unsafe {
            let _ = DwmUnregisterThumbnail(self.0);
        }
    }
}

pub fn moved(r: RECT, x: i32, y: i32) -> RECT {
    RECT { left: r.left + x, top: r.top + y, right: r.right + x, bottom: r.bottom + y }
}

/// The part of a window one can see, without the invisible borders.
pub fn frame(h: HWND) -> RECT {
    let mut r = RECT::default();
    unsafe {
        let size = size_of::<RECT>() as u32;
        if DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, (&raw mut r).cast(), size).is_err() {
            let _ = GetWindowRect(h, &mut r);
        }
    }
    r
}

pub struct Stage {
    pub surf: Surface,
    /// Where it is on the screen.
    pub area: RECT,
    /// Wallpaper and the windows that stay where they are.
    _back: Vec<Picture>,
}

impl Stage {
    /// Clear as air: only what is put on it can be seen.
    pub fn clear(area: RECT) -> Option<Self> {
        let surf = Surface::bare(w!("Windows Flow Window"), false, area).ok()?;
        Self::pass(&surf);
        Some(Self { surf, area, _back: Vec::new() })
    }

    /// The desktop as it is, but without `gone`. For a window that is there already and
    /// shall be seen coming.
    pub fn desktop(area: RECT, gone: HWND) -> Option<Self> {
        // Only what can be seen, for every picture costs the graphics card time. The front
        // window comes first; what lies behind one that fills the area is of no interest.
        let mut seen = Vec::new();
        let mut filled = false;
        for h in apps::shown().into_iter().filter(|h| *h != gone) {
            let r = frame(h);
            if r.left < area.right && r.right > area.left && r.top < area.bottom && r.bottom > area.top {
                seen.push((h, r));
            }
            filled =
                r.left <= area.left && r.right >= area.right && r.top <= area.top && r.bottom >= area.bottom;
            if filled {
                break;
            }
        }
        let title = w!("Windows Flow Window");
        let mut stage = if filled {
            Self { surf: Surface::bare(title, false, area).ok()?, area, _back: Vec::new() }
        } else {
            Self::wallpaper(area, title, false)?
        };
        Self::pass(&stage.surf);
        for (h, r) in seen.into_iter().rev() {
            if let Some(p) = Picture::new(stage.surf.hwnd, h) {
                p.put(moved(r, -area.left, -area.top), None, 1.0);
                stage._back.push(p);
            }
        }
        Some(stage)
    }

    /// Nothing but the wallpaper, with what lies on it.
    pub fn wallpaper(area: RECT, title: PCWSTR, focusable: bool) -> Option<Self> {
        let surf = Surface::bare(title, focusable, area).ok()?;
        let mut back = Vec::new();
        unsafe {
            if let Ok(h) = FindWindowW(w!("Progman"), None) {
                if let Some(p) = Picture::new(surf.hwnd, h) {
                    let mut r = RECT::default();
                    let _ = GetWindowRect(h, &mut r);
                    p.put(moved(r, -area.left, -area.top), None, 1.0);
                    back.push(p);
                }
            }
        }
        Some(Self { surf, area, _back: back })
    }

    /// Clicks go to what is below.
    pub fn through(&mut self) {
        Self::pass(&self.surf);
    }

    /// Put these windows on it as they stand, the front one first.
    pub fn add(&mut self, windows: &[HWND]) {
        for h in windows.iter().rev() {
            if let Some(p) = Picture::new(self.surf.hwnd, *h) {
                p.put(moved(frame(*h), -self.area.left, -self.area.top), None, 1.0);
                self._back.push(p);
            }
        }
    }

    fn pass(surf: &Surface) {
        unsafe {
            let style = GetWindowLongPtrW(surf.hwnd, GWL_EXSTYLE);
            SetWindowLongPtrW(surf.hwnd, GWL_EXSTYLE, style | WS_EX_TRANSPARENT.0 as isize);
        }
    }

    /// Above all programs, but below our dock and bar and the taskbar.
    /// Returns the one it is right below.
    pub fn show(&mut self, ours: &[HWND]) -> HWND {
        let bars: Vec<HWND> = ours.iter().copied().chain(taskbar::bars()).collect();
        let mut last = ours[0];
        unsafe {
            let mut h = GetWindow(ours[0], GW_HWNDFIRST).unwrap_or_default();
            for _ in 0..2000 {
                if h.is_invalid() {
                    break;
                }
                let topmost = GetWindowLongPtrW(h, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 != 0;
                if topmost && bars.contains(&h) && IsWindowVisible(h).as_bool() {
                    last = h;
                }
                h = GetWindow(h, GW_HWNDNEXT).unwrap_or_default();
            }
            let same = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
            let _ = SetWindowPos(self.surf.hwnd, Some(last), 0, 0, 0, 0, same);
        }
        self.surf.show(true);
        last
    }
}
