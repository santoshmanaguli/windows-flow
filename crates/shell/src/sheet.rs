//! A sheet of glass that opens over everything, takes the keyboard, and closes when the
//! person clicks elsewhere. The menus and the control centre are written on it.

use crate::{cx::Cx, win::Surface};
use std::time::Instant;
use taranga_core::motion::Spring;
use taranga_paint::Rect;
use windows::{
    core::{Result, PCWSTR},
    Win32::UI::{Input::KeyboardAndMouse::SetFocus, WindowsAndMessaging::SetForegroundWindow},
};

/// Room around the glass for its shadow, in logical pixels.
const EDGE: f32 = 34.0;

pub struct Sheet {
    pub surf: Surface,
    pub open: bool,
    opened: Instant,
    show: Spring,
    strip: Vec<u32>,
    pos: (i32, i32),
    /// Comes up from the dock instead of down from the bar.
    upward: bool,
    pub dirty: bool,
}

impl Sheet {
    pub fn new(title: PCWSTR) -> Result<Self> {
        Ok(Self {
            surf: Surface::new(title, true)?,
            open: false,
            opened: Instant::now(),
            show: Spring::new(0.0, 0.18, 1.0),
            strip: Vec::new(),
            pos: (0, 0),
            upward: false,
            dirty: false,
        })
    }

    /// Open glass of `w` by `h` pixels at `x`, `y` on the screen; `y` is the bottom when
    /// `upward`. It is moved as needed to stay on the screen.
    pub fn open(&mut self, cx: &Cx, x: i32, y: i32, w: f32, h: f32, upward: bool) {
        let edge = (EDGE * cx.scale) as i32;
        let (w, h) = (w.ceil() as i32, h.ceil() as i32);
        let gap = (8.0 * cx.scale) as i32;
        let s = cx.screen;
        let x = x.min(s.right - w - gap).max(s.left + gap);
        let y = if upward { y - h } else { y }.min(s.bottom - h - gap).max(s.top + gap);
        self.surf.resize(w + 2 * edge, h + 2 * edge);
        self.pos = (x - edge, y - edge);
        self.reglass(cx);
        self.upward = upward;
        self.open = true;
        self.opened = Instant::now();
        self.show.snap(0.0);
        self.show.target = 1.0;
        self.dirty = true;
    }

    /// The wallpaper or the theme changed, or we moved.
    pub fn reglass(&mut self, cx: &Cx) {
        let (x, y) = (self.pos.0 - cx.screen.left, self.pos.1 - cx.screen.top);
        self.strip = cx.back.strip(x, y, self.surf.w, self.surf.h);
        self.dirty = true;
    }

    /// Call after the first picture is painted.
    pub fn appear(&mut self) {
        self.surf.show(true);
        self.take_keyboard();
    }

    fn take_keyboard(&self) {
        unsafe {
            let _ = SetForegroundWindow(self.surf.hwnd);
            let _ = SetFocus(Some(self.surf.hwnd));
        }
    }

    pub fn close(&mut self) {
        self.open = false;
        self.show.target = 0.0;
        self.dirty = true;
    }

    /// See `Finder::blurred`.
    pub fn blurred(&mut self) {
        if self.open && self.opened.elapsed().as_millis() < 250 {
            self.take_keyboard();
        } else {
            self.close();
        }
    }

    pub fn step(&mut self, dt: f32, cx: &Cx) -> bool {
        if cx.calm {
            self.show.snap(self.show.target);
        }
        let busy = self.show.step(dt);
        if !self.open && !busy && self.surf.visible {
            self.surf.show(false);
            self.dirty = false;
        }
        busy
    }

    /// Where the glass is inside the window.
    pub fn glass(&self, cx: &Cx) -> Rect {
        let edge = (EDGE * cx.scale).floor();
        let (w, h) = (self.surf.w as f32, self.surf.h as f32);
        Rect::new(edge, edge, w - 2.0 * edge, h - 2.0 * edge)
    }

    /// Clear, lay down the glass, and let `draw` write on it.
    pub fn paint(
        &mut self,
        cx: &mut Cx,
        round: f32,
        draw: impl FnOnce(&mut taranga_paint::Canvas, &mut Cx, Rect),
    ) {
        let r = self.glass(cx);
        let mut c = self.surf.canvas();
        c.clear();
        cx.plate(&mut c, r, round, &self.strip, 22.0 * cx.scale);
        draw(&mut c, cx, r);
        let k = self.show.value.clamp(0.0, 1.0);
        let slide = ((1.0 - k) * 8.0 * cx.scale) as i32 * if self.upward { 1 } else { -1 };
        self.surf.present(self.pos.0, self.pos.1 + slide, k);
        self.dirty = false;
    }
}
