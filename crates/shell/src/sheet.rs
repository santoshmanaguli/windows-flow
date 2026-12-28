//! A sheet of glass that opens over everything, takes the keyboard, and closes when the
//! person clicks elsewhere. The menus and the control centre are written on it.

use crate::{
    cx::{Cx, Material},
    win::Surface,
};
use flow_core::motion::Spring;
use flow_paint::{Canvas, Rect};
use std::time::Instant;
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
    material: Material,
    strip: Vec<u32>,
    pos: (i32, i32),
    /// There and gone at once, as menus are on macOS.
    pub at_once: bool,
    /// Comes up from the dock instead of down from the bar.
    upward: bool,
    /// Its picture has to be painted again. Coming and going needs no painting.
    pub dirty: bool,
}

impl Sheet {
    pub fn new(title: PCWSTR, material: Material) -> Result<Self> {
        Self::on(Surface::new(title, true)?, material)
    }

    /// One that never takes the keyboard.
    pub fn quiet(title: PCWSTR, material: Material) -> Result<Self> {
        Self::on(Surface::new(title, false)?, material)
    }

    fn on(surf: Surface, material: Material) -> Result<Self> {
        Ok(Self {
            surf,
            open: false,
            opened: Instant::now(),
            show: Spring::new(0.0, 0.16, 1.0),
            material,
            strip: Vec::new(),
            pos: (0, 0),
            at_once: false,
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
        self.show.snap(self.at_once as u8 as f32);
        self.show.target = 1.0;
        self.dirty = true;
    }

    /// Change the size and keep the top left corner.
    pub fn resize(&mut self, cx: &Cx, w: f32, h: f32) {
        let edge = (EDGE * cx.scale) as i32;
        self.surf.resize(w.ceil() as i32 + 2 * edge, h.ceil() as i32 + 2 * edge);
        self.reglass(cx);
    }

    /// The wallpaper or the theme changed, or we moved.
    pub fn reglass(&mut self, cx: &Cx) {
        self.strip = cx.strip(self.material, self.pos, self.surf.w, self.surf.h);
        self.dirty = true;
    }

    /// Move by this many pixels, for a sheet that is dragged.
    pub fn shift(&mut self, cx: &Cx, x: i32, y: i32) {
        let edge = (EDGE * cx.scale) as i32;
        let s = cx.screen;
        // Its head has to stay where the pointer can get it.
        let top = s.top - edge;
        self.pos.0 = (self.pos.0 + x).clamp(s.left - self.surf.w * 2 / 3, s.right - self.surf.w / 3);
        self.pos.1 = (self.pos.1 + y).clamp(top, (s.bottom - 2 * edge).max(top));
        self.reglass(cx);
    }

    /// Be there at once, for new contents in a sheet that is already open.
    pub fn settle(&mut self) {
        self.show.snap(1.0);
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
        if cx.calm || self.at_once {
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

    /// Clear, lay down one sheet with corners of `round` if asked, and let `draw` go on. It
    /// gets the strip for more pieces of glass, and the area inside the shadow.
    pub fn paint(
        &mut self,
        cx: &mut Cx,
        round: Option<f32>,
        draw: impl FnOnce(&mut Canvas, &mut Cx, &[u32], Rect),
    ) {
        let r = self.glass(cx);
        let mut c = self.surf.canvas();
        c.clear();
        if let Some(round) = round {
            cx.plate(&mut c, r, round, &self.strip, self.material, 24.0 * cx.scale);
        }
        draw(&mut c, cx, &self.strip, r);
        let (y, k) = self.stands(cx);
        self.surf.present(self.pos.0, y, k);
        self.dirty = false;
    }

    /// Height on the screen and strength, while it comes or goes.
    fn stands(&self, cx: &Cx) -> (i32, f32) {
        let k = self.show.value.clamp(0.0, 1.0);
        let slide = ((1.0 - k) * 6.0 * cx.scale) as i32 * if self.upward { 1 } else { -1 };
        (self.pos.1 + slide, k)
    }

    /// Come or go with the picture as it was last painted.
    pub fn fade(&self, cx: &Cx) {
        let (y, k) = self.stands(cx);
        self.surf.fade(self.pos.0, y, k);
    }
}
