//! The search panel.

use crate::{
    apps,
    cx::{Cx, Material},
    glyph,
    live::ORANGE,
    menu::ACCENT,
    store,
    win::{self, from_wide, wide, Event, Surface},
    worker::Entry,
};
use flow_core::{calc, motion::Spring, search, timer};
use flow_paint::Rect;
use std::{collections::HashMap, time::Instant};
use windows::{
    core::{w, Result},
    Win32::{
        Foundation::*,
        System::{DataExchange::*, Memory::*, Ole::CF_UNICODETEXT},
        UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
};

pub const CARET: usize = 11;
const WIDTH: f32 = 640.0;
const FIELD: f32 = 52.0;
const ROW: f32 = 44.0;
/// Space between the field and the round buttons next to it.
const GAP: f32 = 11.0;
const EDGE: f32 = 40.0;
const MOST: usize = 9;
const USAGE: &str = "usage.txt";

/// What to look through.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Only {
    All,
    Apps,
    Files,
}

enum Do {
    Open(String),
    Copy(String),
    Web(String),
    Timer(u32),
}

struct Row {
    title: String,
    detail: String,
    act: Do,
}

pub struct Finder {
    pub surf: Surface,
    pub open: bool,
    apps: Vec<Entry>,
    files: Vec<Entry>,
    listed: Option<Instant>,
    opened: Instant,
    used: HashMap<String, u32>,
    query: String,
    rows: Vec<Row>,
    chosen: usize,
    only: Only,
    /// The round button under the pointer.
    near: Option<usize>,
    /// 0 is the field with its buttons, 1 is the full width with a list.
    grown: Spring,
    caret: bool,
    show: Spring,
    height: Spring,
    mark: Spring,
    strip: Vec<u32>,
    pos: (i32, i32),
    pub dirty: bool,
}

impl Finder {
    pub fn new() -> Result<Self> {
        let used = store::read(USAGE).unwrap_or_default();
        let used = used.lines().filter_map(|l| {
            let (n, t) = l.split_once('\t')?;
            Some((t.to_string(), n.parse().ok()?))
        });
        Ok(Self {
            surf: Surface::new(w!("Windows Flow Search"), true)?,
            open: false,
            apps: Vec::new(),
            files: Vec::new(),
            listed: None,
            opened: Instant::now(),
            used: used.collect(),
            query: String::new(),
            rows: Vec::new(),
            chosen: 0,
            only: Only::All,
            near: None,
            grown: Spring::new(0.0, 0.2, 1.0),
            caret: true,
            show: Spring::new(0.0, 0.2, 1.0),
            height: Spring::new(0.0, 0.26, 0.95),
            mark: Spring::new(0.0, 0.16, 1.0),
            strip: Vec::new(),
            pos: (0, 0),
            dirty: false,
        })
    }

    pub fn apps(&self) -> Vec<Entry> {
        self.apps.clone()
    }
    pub fn set_apps(&mut self, a: Vec<Entry>) {
        self.apps = a;
        self.find();
    }
    pub fn set_files(&mut self, f: Vec<Entry>) {
        self.files = f;
        self.find();
    }

    pub fn toggle(&mut self, cx: &mut Cx) {
        if self.open {
            return self.close();
        }
        // Lists older than a minute are read again in the background.
        if self.listed.is_none_or(|t| t.elapsed().as_secs() > 60) {
            self.listed = Some(Instant::now());
            cx.workers.index(cx.cfg.search_files);
        }
        self.open = true;
        self.opened = Instant::now();
        self.query.clear();
        self.only = Only::All;
        self.near = None;
        self.find();
        self.grown.snap(0.0);
        self.height.snap(self.height.target);
        self.show.target = 1.0;
        self.caret = true;
        let f = cx.scale;
        let w = ((WIDTH + 2.0 * EDGE) * f) as i32;
        let h = ((FIELD + ROW * MOST as f32 + 16.0 + 2.0 * EDGE) * f) as i32;
        self.surf.resize(w, h);
        let (x, y) = ((cx.width() - w) / 2, cx.height() * 2 / 9 - (EDGE * f) as i32);
        self.pos = (cx.screen.left + x, cx.screen.top + y.max(0));
        self.strip = cx.strip(Material::Thick, self.pos, w, h);
        self.paint(cx);
        self.surf.show(true);
        self.take_keyboard();
        unsafe {
            SetTimer(Some(self.surf.hwnd), CARET, 530, None);
        }
    }

    fn take_keyboard(&self) {
        unsafe {
            let _ = SetForegroundWindow(self.surf.hwnd);
            let _ = SetFocus(Some(self.surf.hwnd));
        }
    }

    /// Another window took the keyboard. While opening, that is only the old window
    /// letting go late; afterwards it means the person moved on.
    pub fn blurred(&mut self) {
        if self.open && self.opened.elapsed().as_millis() < 250 {
            self.take_keyboard();
        } else {
            self.close();
        }
    }

    pub fn close(&mut self) {
        if self.open {
            self.open = false;
            self.show.target = 0.0;
            self.dirty = true;
            unsafe {
                let _ = KillTimer(Some(self.surf.hwnd), CARET);
            }
        }
    }

    pub fn blink(&mut self) {
        self.caret = !self.caret;
        self.dirty = true;
    }

    fn find(&mut self) {
        self.rows.clear();
        let q = self.query.trim().to_string();
        if let Some(v) = calc::eval(&q) {
            let text = calc::show(v);
            self.rows.push(Row { title: format!("= {text}"), detail: "Copy".into(), act: Do::Copy(text) });
        }
        if let Some(s) = timer::parse(&q) {
            let title = format!("Start a timer for {}", timer::show(s));
            self.rows.push(Row { title, detail: "Timer".into(), act: Do::Timer(s) });
        }
        let used = |t: &str| (self.used.get(t).copied().unwrap_or(0) * 12).min(150) as i32;
        let mut hits: Vec<(i32, &Entry, &str)> = Vec::new();
        for (list, kind, less, most) in [(&self.apps, "Application", 0, 6), (&self.files, "", 40, 6)] {
            let apps = !kind.is_empty();
            if self.only == if apps { Only::Files } else { Only::Apps } {
                continue;
            }
            let names = list.iter().map(|e| e.name.as_str());
            for (i, s) in search::rank(&q, names, |i| used(&list[i].target), most) {
                hits.push((s - less, &list[i], kind));
            }
        }
        // Only apps, nothing typed: the ones used most, then the rest by name.
        if q.is_empty() && self.only == Only::Apps {
            let mut all: Vec<&Entry> = self.apps.iter().collect();
            all.sort_by_key(|e| std::cmp::Reverse(self.used.get(&e.target).copied().unwrap_or(0)));
            hits.extend(all.into_iter().take(MOST - 1).map(|e| (0, e, "Application")));
        }
        hits.sort_by_key(|h| -h.0);
        let room = MOST - 1 - self.rows.len();
        for (_, e, kind) in hits.into_iter().take(room) {
            let folder = || {
                let p = std::path::Path::new(&e.target).parent()?.file_name()?;
                Some(p.to_string_lossy().into_owned())
            };
            let detail = if kind.is_empty() { folder().unwrap_or_default() } else { kind.into() };
            self.rows.push(Row { title: e.name.clone(), detail, act: Do::Open(e.target.clone()) });
        }
        if !q.is_empty() {
            self.rows.push(Row {
                title: format!("Search the web for \u{201c}{q}\u{201d}"),
                detail: "Browser".into(),
                act: Do::Web(q),
            });
        }
        self.chosen = self.chosen.min(self.rows.len().saturating_sub(1));
        self.height.target = self.rows.len() as f32;
        let wide = !self.query.is_empty() || self.only != Only::All;
        self.grown.target = wide as u8 as f32;
        self.mark.target = self.chosen as f32;
        self.dirty = true;
    }

    fn typed(&mut self) {
        self.chosen = 0;
        self.mark.snap(0.0);
        self.caret = true;
        self.find();
    }

    pub fn char(&mut self, ch: char) {
        if self.open && !ch.is_control() && self.query.chars().count() < 200 {
            self.query.push(ch);
            self.typed();
        }
    }

    pub fn key(&mut self, key: u16) {
        if !self.open {
            return;
        }
        let ctrl = unsafe { GetKeyState(VK_CONTROL.0 as i32) } < 0;
        let n = self.rows.len();
        match VIRTUAL_KEY(key) {
            VK_ESCAPE => self.close(),
            VK_RETURN => self.go(self.chosen),
            VK_DOWN | VK_TAB if n > 0 => self.choose((self.chosen + 1) % n),
            VK_UP if n > 0 => self.choose((self.chosen + n - 1) % n),
            VK_BACK if ctrl => {
                let kept = self.query.trim_end().rfind(' ').map_or(0, |i| i + 1);
                self.query.truncate(kept);
                self.typed();
            }
            VK_BACK => {
                if self.query.pop().is_none() {
                    self.only = Only::All;
                }
                self.typed();
            }
            VK_V if ctrl => {
                let text = paste().unwrap_or_default();
                let text: String = text.chars().filter(|c| !c.is_control()).take(200).collect();
                self.query.push_str(&text);
                self.typed();
            }
            VK_A | VK_U if ctrl => {
                self.query.clear();
                self.typed();
            }
            _ => {}
        }
    }

    fn choose(&mut self, i: usize) {
        self.chosen = i;
        self.mark.target = i as f32;
        self.dirty = true;
    }

    fn row_at(&self, cx: &Cx, x: i32, y: i32) -> Option<usize> {
        let (x, y) = (x as f32 / cx.scale - EDGE, y as f32 / cx.scale - EDGE - FIELD - 7.0);
        let inside = (0.0..WIDTH).contains(&x) && y >= 0.0;
        inside.then_some((y / ROW) as usize).filter(|i| *i < self.rows.len())
    }

    /// The round buttons, left to right.
    fn buttons(f: f32) -> [Rect; 3] {
        let first = EDGE + WIDTH - 3.0 * FIELD - 2.0 * GAP;
        std::array::from_fn(|i| {
            Rect::new((first + i as f32 * (FIELD + GAP)) * f, EDGE * f, FIELD * f, FIELD * f)
        })
    }

    fn button_at(&self, cx: &Cx, x: i32, y: i32) -> Option<usize> {
        let there = self.grown.target < 0.5;
        Self::buttons(cx.scale).iter().position(|r| there && r.contains(x as f32, y as f32))
    }

    pub fn moved(&mut self, cx: &Cx, x: i32, y: i32) {
        if let Some(i) = self.row_at(cx, x, y).filter(|i| *i != self.chosen) {
            self.choose(i);
        }
        let near = self.button_at(cx, x, y);
        if near != self.near {
            self.near = near;
            self.dirty = true;
        }
    }

    pub fn click(&mut self, cx: &Cx, x: i32, y: i32) {
        match self.button_at(cx, x, y) {
            Some(2) => {
                self.close();
                clipboard_history();
            }
            Some(i) => {
                self.only = if i == 0 { Only::Apps } else { Only::Files };
                self.typed();
            }
            None => {
                if let Some(i) = self.row_at(cx, x, y) {
                    self.go(i);
                }
            }
        }
    }

    fn go(&mut self, i: usize) {
        let Some(row) = self.rows.get(i) else { return };
        match &row.act {
            Do::Copy(t) => copy(self.surf.hwnd, t),
            Do::Timer(s) => win::push(Event::Countdown(*s)),
            Do::Web(q) => {
                let coded: String = q
                    .bytes()
                    .map(|b| match b {
                        b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' => (b as char).to_string(),
                        _ => format!("%{b:02X}"),
                    })
                    .collect();
                apps::open(&format!("https://www.google.com/search?q={coded}"));
            }
            Do::Open(t) => {
                apps::open(t);
                *self.used.entry(t.clone()).or_default() += 1;
                let mut all: Vec<_> = self.used.iter().collect();
                all.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
                let lines = all.iter().take(200).map(|(t, n)| format!("{n}\t{t}\n"));
                store::write(USAGE, &lines.collect::<String>());
            }
        }
        self.close();
    }

    pub fn step(&mut self, dt: f32, cx: &Cx) -> bool {
        if cx.calm {
            for s in [&mut self.show, &mut self.height, &mut self.mark, &mut self.grown] {
                s.snap(s.target);
            }
        }
        let mut busy = false;
        for s in [&mut self.height, &mut self.mark, &mut self.grown] {
            busy |= s.step(dt);
        }
        self.dirty |= busy;
        busy |= self.show.step(dt);
        if !self.open && !busy && self.surf.visible {
            self.surf.show(false);
            self.rows.clear();
            self.dirty = false;
        }
        busy
    }

    pub fn paint(&mut self, cx: &mut Cx) {
        let f = cx.scale;
        let show = self.show.value.clamp(0.0, 1.0);
        let grown = self.grown.value.clamp(0.0, 1.0);
        let rows = self.height.value.max(0.0);
        let list = if rows > 0.01 { rows * ROW + 14.0 * rows.min(1.0) } else { 0.0 };
        let buttons = Self::buttons(f);
        let narrow = buttons[0].x - (EDGE + GAP) * f;
        let wide = narrow + (WIDTH * f - narrow) * grown;
        let r = Rect::new(EDGE * f, EDGE * f, wide, (FIELD + list) * f);
        let ink = cx.ink();
        let round = FIELD * f / 2.0;
        let mut c = self.surf.canvas();
        c.clear();
        // The buttons slide under the field as it grows over them.
        if grown < 0.98 {
            for (i, b) in buttons.iter().enumerate() {
                let b = Rect { x: b.x - 24.0 * f * grown, ..*b };
                cx.plate(&mut c, b, round, &self.strip, Material::Thick, 18.0 * f);
                if self.near == Some(i) {
                    c.rrect(b, round, ink.alpha(0.09));
                }
                let (o, g) = ((b.x + b.w / 2.0, b.y + b.h / 2.0), f * 1.1);
                let tone = ink.alpha(0.78 * (1.0 - grown));
                match i {
                    0 => glyph::apps(&mut c, o, g, tone),
                    1 => glyph::folder(&mut c, o, g, tone),
                    _ => glyph::sheets(&mut c, o, g, tone),
                }
            }
        }
        cx.plate(&mut c, r, round, &self.strip, Material::Thick, 26.0 * f);

        let mid = r.y + FIELD * f / 2.0;
        glyph::lens(&mut c, (r.x + 29.0 * f, mid), f * 1.5, ink.alpha(0.6));
        let left = r.x + 54.0 * f;
        let size = 22.0 * f;
        let mut end = left;
        if self.query.is_empty() {
            let ask = match self.only {
                Only::All => "Search",
                Only::Apps => "Search Applications",
                Only::Files => "Search Files",
            };
            let m = cx.text.get(ask, size, false, r.w - 80.0 * f);
            c.mask(&m, left, mid - m.h as f32 / 2.0, ink.alpha(0.36));
        } else {
            // Keep the end in sight: that is where people type.
            let room = WIDTH * f - 90.0 * f;
            let chars: Vec<char> = self.query.chars().collect();
            let mut from = chars.len().saturating_sub(70);
            let m = loop {
                let part: String = chars[from..].iter().collect();
                let m = cx.text.get(&part, size, false, 8000.0);
                if m.w as f32 <= room || from + 1 >= chars.len() {
                    break m;
                }
                from += 2.min(chars.len() - from - 1);
            };
            c.mask(&m, left, mid - m.h as f32 / 2.0, ink);
            end += m.w as f32;
        }
        if self.caret && self.open {
            c.rrect(Rect::new(end - f, mid - 13.0 * f, 2.0 * f, 26.0 * f), f, ACCENT);
        }

        if rows > 0.01 {
            let line = Rect::new(r.x + 18.0 * f, r.y + FIELD * f, r.w - 36.0 * f, 1.0);
            c.rrect(line, 0.0, ink.alpha(0.12 * rows.min(1.0)));
        }
        let top = r.y + (FIELD + 7.0) * f;
        let visible = r.bottom() - 7.0 * f;
        if !self.rows.is_empty() {
            let y = top + self.mark.value * ROW * f;
            if y + ROW * f <= visible + 6.0 * f {
                let m = Rect::new(r.x + 9.0 * f, y, r.w - 18.0 * f, ROW * f);
                c.rrect(m, 14.0 * f, ink.alpha(if cx.dark { 0.14 } else { 0.09 }));
            }
        }
        for (i, row) in self.rows.iter().enumerate() {
            let y = top + i as f32 * ROW * f;
            // Rows fade in as the panel reaches them.
            let a = ((visible - y) / (ROW * f)).clamp(0.0, 1.0) * grown;
            if a <= 0.05 {
                break;
            }
            let line = y + ROW * f / 2.0;
            let pic = Rect::new(r.x + 19.0 * f, line - 15.0 * f, 30.0 * f, 30.0 * f);
            let o = (pic.x + pic.w / 2.0, line);
            match &row.act {
                Do::Open(t) => cx.draw_icon(&mut c, t, &row.title, pic, a),
                Do::Web(_) => {
                    c.circle(o, 13.0 * f, ink.alpha(0.12 * a));
                    glyph::lens(&mut c, o, f, ink.alpha(0.8 * a));
                }
                Do::Timer(_) => {
                    c.circle(o, 13.0 * f, ORANGE.alpha(0.2 * a));
                    glyph::timer(&mut c, o, f * 0.95, ORANGE.alpha(a));
                }
                Do::Copy(_) => {
                    c.circle(o, 13.0 * f, ink.alpha(0.12 * a));
                    for dy in [-2.4, 2.4] {
                        let y = o.1 + dy * f;
                        c.line((o.0 - 4.2 * f, y), (o.0 + 4.2 * f, y), 1.7 * f, ink.alpha(0.8 * a));
                    }
                }
            }
            let d = cx.text.get(&row.detail, 12.0 * f, false, 170.0 * f);
            let t = cx.text.get(&row.title, 14.0 * f, false, WIDTH * f - 110.0 * f - d.w as f32);
            c.mask(&t, r.x + 60.0 * f, line - t.h as f32 / 2.0, ink.alpha(a));
            c.mask(&d, r.right() - 24.0 * f - d.w as f32, line - d.h as f32 / 2.0, ink.alpha(0.5 * a));
        }
        let drop = ((1.0 - show) * -8.0 * f) as i32;
        self.surf.present(self.pos.0, self.pos.1 + drop, show);
        self.dirty = false;
    }

    /// Come or go with the picture as it was last painted.
    pub fn fade(&self, cx: &Cx) {
        let show = self.show.value.clamp(0.0, 1.0);
        let drop = ((1.0 - show) * -8.0 * cx.scale) as i32;
        self.surf.fade(self.pos.0, self.pos.1 + drop, show);
    }
}

/// Open the clipboard history of Windows, as Win+V does.
fn clipboard_history() {
    crate::win::press(&[VK_LWIN, VK_V]);
}

fn copy(owner: HWND, text: &str) {
    let text = wide(text);
    unsafe {
        if OpenClipboard(Some(owner)).is_err() {
            return;
        }
        let _ = EmptyClipboard();
        if let Ok(m) = GlobalAlloc(GMEM_MOVEABLE, text.len() * 2) {
            let p = GlobalLock(m) as *mut u16;
            if !p.is_null() {
                std::ptr::copy_nonoverlapping(text.as_ptr(), p, text.len());
                let _ = GlobalUnlock(m);
                let _ = SetClipboardData(CF_UNICODETEXT.0 as u32, Some(HANDLE(m.0)));
            }
        }
        let _ = CloseClipboard();
    }
}

fn paste() -> Option<String> {
    unsafe {
        OpenClipboard(None).ok()?;
        let text = GetClipboardData(CF_UNICODETEXT.0 as u32).ok().and_then(|h| {
            let m = HGLOBAL(h.0);
            let p = GlobalLock(m) as *const u16;
            if p.is_null() {
                return None;
            }
            // Bounded by the size of the block, in case the closing zero is missing.
            let t = from_wide(std::slice::from_raw_parts(p, GlobalSize(m) / 2));
            let _ = GlobalUnlock(m);
            Some(t)
        });
        let _ = CloseClipboard();
        text
    }
}
