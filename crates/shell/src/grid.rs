//! Icons in rows on a sheet of glass: all apps, or the newest downloads.

use crate::{
    apps,
    cx::{Cx, Material},
    glyph,
    sheet::Sheet,
    worker::Entry,
};
use flow_core::search;
use flow_paint::Rect;
use windows::{
    core::{w, Result},
    Win32::UI::Input::KeyboardAndMouse::*,
};

const CELL: (f32, f32) = (108.0, 104.0);
const PAD: f32 = 20.0;
const HEAD: f32 = 54.0;

#[derive(Clone, Copy, PartialEq)]
pub enum What {
    Apps,
    Downloads,
}

pub struct Grid {
    pub sheet: Sheet,
    pub what: What,
    all: Vec<Entry>,
    /// Those that fit what was typed.
    found: Vec<usize>,
    typed: String,
    /// First row on show.
    top: usize,
    hot: Option<usize>,
    size: (usize, usize),
}

impl Grid {
    pub fn new() -> Result<Self> {
        Ok(Self {
            sheet: Sheet::new(w!("Windows Flow Apps"), Material::Thick)?,
            what: What::Apps,
            all: Vec::new(),
            found: Vec::new(),
            typed: String::new(),
            top: 0,
            hot: None,
            size: (1, 1),
        })
    }

    /// Open above the dock at `x`, with its foot at `y`.
    pub fn open(&mut self, cx: &mut Cx, what: What, all: Vec<Entry>, x: i32, y: i32) {
        let f = cx.scale;
        self.what = what;
        self.typed.clear();
        self.top = 0;
        self.hot = None;
        self.size = match what {
            What::Apps => (7, 4),
            What::Downloads => (4, 3),
        };
        // Small screens get fewer.
        let high = (y - cx.screen.top) as f32 / f - HEAD - PAD - 40.0;
        self.size.1 = self.size.1.min((high / CELL.1) as usize).max(1);
        let w = (self.size.0 as f32 * CELL.0 + 2.0 * PAD) * f;
        let h = (self.size.1 as f32 * CELL.1 + HEAD + PAD) * f;
        self.sheet.open(cx, x - (w / 2.0) as i32, y, w, h, true);
        self.set(all);
        self.paint(cx);
        self.sheet.appear();
    }

    pub fn set(&mut self, mut all: Vec<Entry>) {
        if self.what == What::Apps {
            // Programs bring links to their manuals and web pages along.
            let paper = [".chm", ".html", ".htm", ".url", ".txt", ".pdf", ".rtf", ".md"];
            all.retain(|e| {
                let t = e.target.to_lowercase();
                !t.contains("http:") && !t.contains("https:") && !paper.iter().any(|p| t.ends_with(p))
            });
            all.sort_by_key(|e| e.name.to_lowercase());
        }
        self.all = all;
        self.find();
    }

    /// The icons on it are needed as long as it is open.
    pub fn uses(&self, target: &str) -> bool {
        self.sheet.open && self.all.iter().any(|e| e.target == target)
    }

    fn find(&mut self) {
        let q = self.typed.trim();
        self.found = if q.is_empty() {
            (0..self.all.len()).collect()
        } else {
            let names = self.all.iter().map(|e| e.name.as_str());
            search::rank(q, names, |_| 0, self.size.0 * self.size.1).into_iter().map(|(i, _)| i).collect()
        };
        self.top = 0;
        self.hot = (!q.is_empty() && !self.found.is_empty()).then_some(0);
        self.sheet.dirty = true;
    }

    fn cell(&self, cx: &Cx, slot: usize) -> Rect {
        let (f, g) = (cx.scale, self.sheet.glass(cx));
        let (col, row) = (slot % self.size.0, slot / self.size.0);
        Rect::new(
            g.x + (PAD + col as f32 * CELL.0) * f,
            g.y + (HEAD + row as f32 * CELL.1) * f,
            CELL.0 * f,
            CELL.1 * f,
        )
    }

    /// The button at the top right.
    fn button(&self, cx: &Cx) -> Rect {
        let (f, g) = (cx.scale, self.sheet.glass(cx));
        Rect::new(g.right() - (PAD + 128.0) * f, g.y + 14.0 * f, 128.0 * f, 28.0 * f)
    }

    fn at(&self, cx: &Cx, x: i32, y: i32) -> Option<usize> {
        let shown = (self.found.len() - (self.top * self.size.0).min(self.found.len()))
            .min(self.size.0 * self.size.1);
        (0..shown)
            .find(|s| self.cell(cx, *s).contains(x as f32, y as f32))
            .map(|s| s + self.top * self.size.0)
    }

    pub fn moved(&mut self, cx: &Cx, x: i32, y: i32) {
        let hot = self.at(cx, x, y);
        if hot != self.hot && (hot.is_some() || self.typed.is_empty()) {
            self.hot = hot;
            self.sheet.dirty = true;
        }
    }

    pub fn click(&mut self, cx: &Cx, x: i32, y: i32) {
        if self.what == What::Downloads && self.button(cx).contains(x as f32, y as f32) {
            self.sheet.close();
            return apps::open(apps::DOWNLOADS);
        }
        if let Some(i) = self.at(cx, x, y) {
            self.go(i);
        }
    }

    fn go(&mut self, i: usize) {
        if let Some(e) = self.found.get(i).and_then(|i| self.all.get(*i)) {
            apps::open(&e.target);
            self.sheet.close();
        }
    }

    fn rows(&self) -> usize {
        self.found.len().div_ceil(self.size.0)
    }

    pub fn wheel(&mut self, by: i32) {
        let last = self.rows().saturating_sub(self.size.1);
        let top = if by > 0 { self.top.saturating_sub(1) } else { (self.top + 1).min(last) };
        if top != self.top {
            self.top = top;
            self.hot = None;
            self.sheet.dirty = true;
        }
    }

    pub fn char(&mut self, ch: char) {
        if !ch.is_control() && self.typed.chars().count() < 60 && (ch != ' ' || !self.typed.is_empty()) {
            self.typed.push(ch);
            self.find();
        }
    }

    pub fn key(&mut self, key: u16) {
        let (n, wide) = (self.found.len(), self.size.0);
        let now = self.hot;
        let next = match VIRTUAL_KEY(key) {
            VK_ESCAPE if self.typed.is_empty() => return self.sheet.close(),
            VK_ESCAPE => {
                self.typed.clear();
                return self.find();
            }
            VK_BACK => {
                self.typed.pop();
                return self.find();
            }
            VK_RETURN => return now.into_iter().for_each(|i| self.go(i)),
            _ if n == 0 => return,
            VK_RIGHT | VK_TAB => now.map_or(0, |i| (i + 1).min(n - 1)),
            VK_LEFT => now.map_or(0, |i| i.saturating_sub(1)),
            VK_DOWN => now.map_or(0, |i| (i + wide).min(n - 1)),
            VK_UP => now.map_or(0, |i| i.checked_sub(wide).unwrap_or(i)),
            _ => return,
        };
        self.hot = Some(next);
        let row = next / wide;
        self.top = self.top.clamp((row + 1).saturating_sub(self.size.1), row);
        self.sheet.dirty = true;
    }

    pub fn paint(&mut self, cx: &mut Cx) {
        let first = self.top * self.size.0;
        let cells: Vec<(usize, Rect, Entry)> = (first
            ..self.found.len().min(first + self.size.0 * self.size.1))
            .map(|i| (i, self.cell(cx, i - first), self.all[self.found[i]].clone()))
            .collect();
        let (hot, what, typed, button) = (self.hot, self.what, self.typed.clone(), self.button(cx));
        let (rows, high, top) = (self.rows(), self.size.1, self.top);
        self.sheet.paint(cx, Some(24.0 * cx.scale), |c, cx, _, g| {
            let f = cx.scale;
            let ink = cx.ink();
            let mid = g.y + 28.0 * f;
            if what == What::Apps {
                glyph::lens(c, (g.x + (PAD + 14.0) * f, mid), f * 1.05, ink.alpha(0.6));
                let (words, tone) = if typed.is_empty() { ("Apps", 0.5) } else { (typed.as_str(), 1.0) };
                let m = cx.text.get(words, 17.0 * f, false, g.w * 0.7);
                c.mask(&m, g.x + (PAD + 32.0) * f, mid - m.h as f32 / 2.0, ink.alpha(tone));
            } else {
                let m = cx.text.get("Downloads", 17.0 * f, true, g.w * 0.5);
                c.mask(&m, g.x + (PAD + 10.0) * f, mid - m.h as f32 / 2.0, ink);
                c.rrect(button, 14.0 * f, ink.alpha(0.09));
                let m = cx.text.get("Open in Explorer", 12.5 * f, false, button.w);
                let x = button.x + (button.w - m.w as f32) / 2.0;
                c.mask(&m, x, button.y + (button.h - m.h as f32) / 2.0, ink);
            }
            if cells.is_empty() {
                let m = cx.text.get("Nothing here", 13.0 * f, false, g.w);
                c.mask(&m, g.x + (g.w - m.w as f32) / 2.0, g.y + g.h * 0.5, ink.alpha(0.5));
            }
            for (i, r, e) in &cells {
                if hot == Some(*i) {
                    c.rrect(r.grow(-3.0 * f), 14.0 * f, ink.alpha(0.10));
                }
                let s = 56.0 * f;
                let icon = Rect::new(r.x + (r.w - s) / 2.0, r.y + 11.0 * f, s, s);
                cx.draw_icon(c, &e.target, &e.name, icon, 1.0);
                let m = cx.text.get(&e.name, 12.0 * f, false, r.w - 12.0 * f);
                c.mask(&m, r.x + (r.w - m.w as f32) / 2.0, r.y + 73.0 * f, ink);
            }
            if rows > high {
                // How far one has scrolled.
                let (tall, room) = (g.h - (HEAD + PAD) * f, rows as f32);
                let bar = Rect::new(
                    g.right() - 9.0 * f,
                    g.y + HEAD * f + tall * top as f32 / room,
                    4.0 * f,
                    tall * high as f32 / room,
                );
                c.rrect(bar, 2.0 * f, ink.alpha(0.28));
            }
        });
    }
}
