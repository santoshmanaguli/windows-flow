//! Menus on glass.

use crate::{
    cx::{Act, Cx, Material},
    glyph,
    sheet::Sheet,
    worker::Net,
};
use taranga_core::motion::Spring;
use taranga_paint::{Color, Rect};
use windows::{
    core::{w, Result},
    Win32::UI::Input::KeyboardAndMouse::*,
};

const ROW: f32 = 24.0;
const GAP: f32 = 11.0;
const PAD: f32 = 5.0;

pub const ACCENT: Color = Color::rgb(0x007aff);
/// An entry that only tells something.
const NOTE: usize = usize::MAX;

pub struct Entry {
    /// 0 is a separator.
    pub id: usize,
    pub text: String,
    /// Shown at the right in a quieter colour.
    pub hint: &'static str,
    pub ticked: bool,
    /// Strength of a network, 1 to 4, and whether it asks for a password.
    pub signal: Option<(u8, bool)>,
}

/// Builds the entries of a menu.
#[derive(Default)]
pub struct List(pub Vec<Entry>);

impl List {
    pub fn add(mut self, id: usize, text: &str, ticked: bool) -> Self {
        self.0.push(Entry { id, text: text.into(), hint: "", ticked, signal: None });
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
    pub fn signal(mut self, bars: u8, locked: bool) -> Self {
        if let Some(e) = self.0.last_mut() {
            e.signal = Some((bars, locked));
        }
        self
    }
    pub fn act(self, a: Act, text: &str) -> Self {
        self.add(a as usize, text, false)
    }
    pub fn tick(self, a: Act, text: &str, on: bool) -> Self {
        self.add(a as usize, text, on)
    }
    pub fn tick_if(self, there: bool, a: Act, text: &str, on: bool) -> Self {
        if there {
            self.tick(a, text, on)
        } else {
            self
        }
    }
    pub fn note(self, text: &str) -> Self {
        self.add(NOTE, text, false)
    }
}

/// Where a menu should open.
#[derive(Clone, Copy)]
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
    at: At,
    hot: Option<usize>,
    /// Top of the highlight, in logical pixels, and how visible it is.
    mark: Spring,
    glow: Spring,
}

impl Menu {
    pub fn new() -> Result<Self> {
        Ok(Self {
            sheet: Sheet::new(w!("Taranga Menu"), Material::Thick)?,
            list: Vec::new(),
            at: At { x: 0, y: 0, upward: false, centred: false },
            hot: None,
            mark: Spring::new(0.0, 0.11, 1.0),
            glow: Spring::new(0.0, 0.12, 1.0),
        })
    }

    pub fn open(&mut self, cx: &mut Cx, list: List, at: At) {
        self.lay(cx, list, at);
        self.paint(cx);
        self.sheet.appear();
    }

    /// New entries for the menu that is open, without opening it again.
    pub fn replace(&mut self, cx: &mut Cx, list: List) {
        let same = self.list.len() == list.0.len()
            && self.list.iter().zip(&list.0).all(|(a, b)| a.id == b.id && a.text == b.text);
        if self.sheet.open && !same {
            self.lay(cx, list, self.at);
            self.sheet.settle();
            self.paint(cx);
        }
    }

    fn lay(&mut self, cx: &mut Cx, list: List, at: At) {
        self.list = list.0;
        self.at = at;
        self.hot = None;
        self.glow.snap(0.0);
        let f = cx.scale;
        let mut wide = 150.0 * f;
        let indent = self.indent();
        for e in &self.list {
            let text = cx.text.get(&e.text, 13.0 * f, false, 320.0 * f).w;
            let hint = if e.signal.is_some() {
                34 * f.ceil() as i32
            } else if e.hint.is_empty() {
                0
            } else {
                cx.text.get(e.hint, 12.0 * f, false, 200.0 * f).w
            };
            wide = wide.max((text + hint) as f32 + (indent + if hint > 0 { 44.0 } else { 22.0 }) * f);
        }
        let tall = (self.top(self.list.len()) + PAD) * f;
        let x = if at.centred { at.x - (wide / 2.0) as i32 } else { at.x };
        self.sheet.open(cx, x, at.y, wide, tall, at.upward);
    }

    /// Where text starts: only menus with ticks leave room for them.
    fn indent(&self) -> f32 {
        if self.list.iter().any(|e| e.ticked) {
            25.0
        } else {
            14.0
        }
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
        (0..self.list.len()).find(|&i| self.can(i) && y >= self.top(i) && y < self.top(i) + ROW)
    }

    fn can(&self, i: usize) -> bool {
        !matches!(self.list[i].id, 0 | NOTE)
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
        let next = |from: usize, by: usize| (1..=n).map(|k| (from + k * by) % n).find(|&i| self.can(i));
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
        let indent = self.indent();
        let (list, hot) = (&self.list, self.hot);
        let (mark, glow) = (self.mark.value, self.glow.value.clamp(0.0, 1.0));
        self.sheet.paint(cx, Some(13.0 * cx.scale), |c, cx, _, r| {
            let f = cx.scale;
            let ink = cx.ink();
            if glow > 0.01 {
                let m = Rect::new(r.x + PAD * f, r.y + mark * f, r.w - 2.0 * PAD * f, ROW * f);
                c.rrect(m, 8.0 * f, ACCENT.alpha(glow));
            }
            let mut y = r.y + PAD * f;
            for (i, e) in list.iter().enumerate() {
                if e.id == 0 {
                    let y0 = (y + GAP * f / 2.0).floor();
                    c.rrect(Rect::new(r.x + 14.0 * f, y0, r.w - 28.0 * f, 1.0), 0.0, ink.alpha(0.13));
                    y += GAP * f;
                    continue;
                }
                let tone = match hot == Some(i) {
                    true => ink.mix(Color::WHITE, glow),
                    false if e.id == NOTE => ink.alpha(0.5),
                    false => ink,
                };
                let mid = y + ROW * f / 2.0;
                if e.ticked {
                    let x = r.x + 14.0 * f;
                    c.line((x - 3.2 * f, mid + 0.4 * f), (x - 0.9 * f, mid + 2.9 * f), 1.5 * f, tone);
                    c.line((x - 0.9 * f, mid + 2.9 * f), (x + 3.4 * f, mid - 3.2 * f), 1.5 * f, tone);
                }
                let m = cx.text.get(&e.text, 13.0 * f, false, 320.0 * f);
                c.mask(&m, r.x + indent * f, mid - m.h as f32 / 2.0, tone);
                if let Some((bars, locked)) = e.signal {
                    let x = r.right() - 22.0 * f;
                    glyph::net(c, (x, mid), f * 0.92, Net::Wifi(bars), tone);
                    if locked {
                        glyph::lock(c, (x - 19.0 * f, mid), f, tone.alpha(0.55));
                    }
                }
                if !e.hint.is_empty() {
                    let m = cx.text.get(e.hint, 12.0 * f, false, 200.0 * f);
                    c.mask(&m, r.right() - 14.0 * f - m.w as f32, mid - m.h as f32 / 2.0, tone.alpha(0.45));
                }
                y += ROW * f;
            }
        });
    }
}
