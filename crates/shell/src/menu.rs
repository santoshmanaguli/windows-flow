//! Menus on glass.

use crate::{cx::Cx, sheet::Sheet};
use taranga_core::motion::Spring;
use taranga_paint::{Color, Rect};
use windows::{
    core::{w, Result},
    Win32::UI::Input::KeyboardAndMouse::*,
};

const ROW: f32 = 28.0;
const GAP: f32 = 11.0;
const PAD: f32 = 6.0;

pub const ACCENT: Color = Color::rgb(0x3d7eea);
const DANGER: Color = Color::rgb(0xd8483f);

pub struct Entry {
    /// 0 is a separator.
    pub id: usize,
    pub text: String,
    /// Shown at the right in a quieter colour.
    pub hint: &'static str,
    pub ticked: bool,
    pub danger: bool,
}

/// Builds the entries of a menu.
#[derive(Default)]
pub struct List(pub Vec<Entry>);

impl List {
    pub fn add(mut self, id: usize, text: &str, ticked: bool) -> Self {
        self.0.push(Entry { id, text: text.into(), hint: "", ticked, danger: false });
        self
    }
    pub fn line(self) -> Self {
        // Never first, never twice in a row.
        if self.0.last().is_none_or(|e| e.id == 0) {
            self
        } else {
            self.add(0, "", false)
        }
    }
    pub fn hint(mut self, hint: &'static str) -> Self {
        if let Some(e) = self.0.last_mut() {
            e.hint = hint;
        }
        self
    }
    pub fn danger(mut self) -> Self {
        if let Some(e) = self.0.last_mut() {
            e.danger = true;
        }
        self
    }
}

/// Where a menu should open.
pub struct At {
    pub x: i32,
    pub y: i32,
    pub upward: bool,
    /// Open centred on `x` instead of starting there.
    pub centred: bool,
}

pub struct Menu {
    pub sheet: Sheet,
    list: Vec<Entry>,
    hot: Option<usize>,
    /// Top of the highlight, in logical pixels, and how visible it is.
    mark: Spring,
    glow: Spring,
}

impl Menu {
    pub fn new() -> Result<Self> {
        Ok(Self {
            sheet: Sheet::new(w!("Taranga Menu"))?,
            list: Vec::new(),
            hot: None,
            mark: Spring::new(0.0, 0.11, 1.0),
            glow: Spring::new(0.0, 0.12, 1.0),
        })
    }

    pub fn open(&mut self, cx: &mut Cx, list: List, at: At) {
        self.list = list.0;
        self.hot = None;
        self.glow.snap(0.0);
        let f = cx.scale;
        let mut wide = 170.0 * f;
        for e in &self.list {
            let text = cx.text.get(&e.text, 13.0 * f, false, 320.0 * f).w;
            let hint = if e.hint.is_empty() { 0 } else { cx.text.get(e.hint, 12.0 * f, false, 200.0 * f).w };
            wide = wide.max((text + hint) as f32 + if hint > 0 { 78.0 } else { 54.0 } * f);
        }
        let tall = (self.top(self.list.len()) + PAD) * f;
        let x = if at.centred { at.x - (wide / 2.0) as i32 } else { at.x };
        self.sheet.open(cx, x, at.y, wide, tall, at.upward);
        self.paint(cx);
        self.sheet.appear();
    }

    fn top(&self, i: usize) -> f32 {
        PAD + self.list[..i].iter().map(|e| if e.id == 0 { GAP } else { ROW }).sum::<f32>()
    }

    fn at(&self, cx: &Cx, x: i32, y: i32) -> Option<usize> {
        let r = self.sheet.glass(cx);
        if !r.contains(x as f32, y as f32) {
            return None;
        }
        let y = (y as f32 - r.y) / cx.scale;
        (0..self.list.len()).find(|&i| self.list[i].id != 0 && y >= self.top(i) && y < self.top(i) + ROW)
    }

    fn set(&mut self, hot: Option<usize>) {
        if hot == self.hot {
            return;
        }
        if let Some(i) = hot {
            let top = self.top(i);
            if self.hot.is_none() {
                self.mark.snap(top);
            }
            self.mark.target = top;
        }
        self.glow.target = hot.is_some() as u8 as f32;
        self.hot = hot;
        self.sheet.dirty = true;
    }

    pub fn moved(&mut self, cx: &Cx, x: i32, y: i32) {
        self.set(self.at(cx, x, y));
    }

    pub fn left(&mut self) {
        self.set(None);
    }

    /// The id that was chosen.
    pub fn click(&mut self, cx: &Cx, x: i32, y: i32) -> Option<usize> {
        let id = self.list[self.at(cx, x, y)?].id;
        self.sheet.close();
        Some(id)
    }

    pub fn key(&mut self, key: u16) -> Option<usize> {
        let n = self.list.len();
        let next =
            |from: usize, by: usize| (1..=n).map(|k| (from + k * by) % n).find(|&i| self.list[i].id != 0);
        match VIRTUAL_KEY(key) {
            VK_ESCAPE => self.sheet.close(),
            VK_DOWN if n > 0 => self.set(next(self.hot.unwrap_or(n - 1), 1)),
            VK_UP if n > 0 => self.set(next(self.hot.unwrap_or(0), n - 1)),
            VK_RETURN => {
                let id = self.list[self.hot?].id;
                self.sheet.close();
                return Some(id);
            }
            _ => {}
        }
        None
    }

    pub fn step(&mut self, dt: f32, cx: &Cx) -> bool {
        if cx.calm {
            self.mark.snap(self.mark.target);
            self.glow.snap(self.glow.target);
        }
        self.sheet.step(dt, cx) | self.mark.step(dt) | self.glow.step(dt)
    }

    pub fn paint(&mut self, cx: &mut Cx) {
        let (list, hot) = (&self.list, self.hot);
        let (mark, glow) = (self.mark.value, self.glow.value.clamp(0.0, 1.0));
        self.sheet.paint(cx, 13.0 * cx.scale, |c, cx, r| {
            let f = cx.scale;
            let ink = cx.ink();
            if glow > 0.01 {
                let bad = hot.is_some_and(|i| list[i].danger);
                let m = Rect::new(r.x + 6.0 * f, r.y + mark * f, r.w - 12.0 * f, ROW * f);
                c.rrect(m, 7.0 * f, if bad { DANGER } else { ACCENT }.alpha(glow));
            }
            let mut y = r.y + PAD * f;
            for (i, e) in list.iter().enumerate() {
                if e.id == 0 {
                    let line = Rect::new(r.x + 14.0 * f, (y + GAP * f / 2.0).floor(), r.w - 28.0 * f, 1.0);
                    c.rrect(line, 0.0, ink.alpha(0.14));
                    y += GAP * f;
                    continue;
                }
                let tone = if hot == Some(i) { ink.mix(Color::WHITE, glow) } else { ink };
                let mid = y + ROW * f / 2.0;
                if e.ticked {
                    let x = r.x + 18.0 * f;
                    c.line((x - 3.6 * f, mid + 0.2 * f), (x - 1.0 * f, mid + 3.0 * f), 1.6 * f, tone);
                    c.line((x - 1.0 * f, mid + 3.0 * f), (x + 4.0 * f, mid - 3.4 * f), 1.6 * f, tone);
                }
                let m = cx.text.get(&e.text, 13.0 * f, false, 320.0 * f);
                c.mask(&m, r.x + 31.0 * f, mid - m.h as f32 / 2.0, tone);
                if !e.hint.is_empty() {
                    let m = cx.text.get(e.hint, 12.0 * f, false, 200.0 * f);
                    c.mask(&m, r.right() - 18.0 * f - m.w as f32, mid - m.h as f32 / 2.0, tone.alpha(0.55));
                }
                y += ROW * f;
            }
        });
    }
}
