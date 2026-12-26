//! The search panel.

use crate::{
    apps,
    cx::Cx,
    store,
    win::{from_wide, wide, Surface},
    worker::Entry,
};
use std::{collections::HashMap, time::Instant};
use taranga_core::{calc, motion::Spring, search};
use taranga_paint::{Color, Rect};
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
const FIELD: f32 = 58.0;
const ROW: f32 = 46.0;
const EDGE: f32 = 40.0;
const MOST: usize = 9;
const USAGE: &str = "usage.txt";

enum Do {
    Open(String),
    Copy(String),
    Web(String),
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
            surf: Surface::new(w!("Taranga Search"), true)?,
            open: false,
            apps: Vec::new(),
            files: Vec::new(),
            listed: None,
            opened: Instant::now(),
            used: used.collect(),
            query: String::new(),
            rows: Vec::new(),
            chosen: 0,
            caret: true,
            show: Spring::new(0.0, 0.2, 1.0),
            height: Spring::new(0.0, 0.26, 0.95),
            mark: Spring::new(0.0, 0.16, 1.0),
            strip: Vec::new(),
            pos: (0, 0),
            dirty: false,
        })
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
        self.find();
        self.height.snap(self.height.target);
        self.show.target = 1.0;
        self.caret = true;
        let f = cx.scale;
        let w = ((WIDTH + 2.0 * EDGE) * f) as i32;
        let h = ((FIELD + ROW * MOST as f32 + 16.0 + 2.0 * EDGE) * f) as i32;
        self.surf.resize(w, h);
        let (x, y) = ((cx.width() - w) / 2, cx.height() / 5 - (EDGE * f) as i32);
        self.pos = (cx.screen.left + x, cx.screen.top + y.max(0));
        self.strip = cx.back.strip(x, y.max(0), w, h);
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
        let used = |t: &str| (self.used.get(t).copied().unwrap_or(0) * 12).min(150) as i32;
        let mut hits: Vec<(i32, &Entry, &str)> = Vec::new();
        for (list, kind, less, most) in [(&self.apps, "App", 0, 6), (&self.files, "", 40, 6)] {
            let names = list.iter().map(|e| e.name.as_str());
            for (i, s) in search::rank(&q, names, |i| used(&list[i].target), most) {
                hits.push((s - less, &list[i], kind));
            }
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
                self.query.pop();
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
        let (x, y) = (x as f32 / cx.scale - EDGE, y as f32 / cx.scale - EDGE - FIELD - 6.0);
        let inside = (0.0..WIDTH).contains(&x) && y >= 0.0;
        inside.then_some((y / ROW) as usize).filter(|i| *i < self.rows.len())
    }

    pub fn moved(&mut self, cx: &Cx, x: i32, y: i32) {
        if let Some(i) = self.row_at(cx, x, y).filter(|i| *i != self.chosen) {
            self.choose(i);
        }
    }

    pub fn click(&mut self, cx: &Cx, x: i32, y: i32) {
        if let Some(i) = self.row_at(cx, x, y) {
            self.go(i);
        }
    }

    fn go(&mut self, i: usize) {
        let Some(row) = self.rows.get(i) else { return };
        match &row.act {
            Do::Copy(t) => copy(self.surf.hwnd, t),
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
            for s in [&mut self.show, &mut self.height, &mut self.mark] {
                s.snap(s.target);
            }
        }
        let mut busy = false;
        for s in [&mut self.show, &mut self.height, &mut self.mark] {
            busy |= s.step(dt);
        }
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
        let rows = self.height.value.max(0.0);
        let list = if rows > 0.01 { rows * ROW + 12.0 * rows.min(1.0) } else { 0.0 };
        let r = Rect::new(EDGE * f, EDGE * f, WIDTH * f, (FIELD + list) * f);
        let ink = cx.ink();
        let round = 18.0 * f;
        let mut c = self.surf.canvas();
        c.clear();
        c.shadow(r, round, 28.0 * f, 9.0 * f, Color::BLACK.alpha(if cx.dark { 0.5 } else { 0.3 }));
        c.glass(r, round, &self.strip);
        c.outline(r, round, 1.0f32.max(0.8 * f), cx.rim());

        let mid = r.y + FIELD * f / 2.0;
        let o = (r.x + 28.0 * f, mid);
        c.arc((o.0 - 2.0 * f, o.1 - 2.0 * f), 6.6 * f, 2.0 * f, 0.0, std::f32::consts::PI, ink.alpha(0.6));
        c.line((o.0 + 3.2 * f, o.1 + 3.2 * f), (o.0 + 7.6 * f, o.1 + 7.6 * f), 2.2 * f, ink.alpha(0.6));
        let left = r.x + 52.0 * f;
        let size = 21.0 * f;
        let mut end = left;
        if self.query.is_empty() {
            let m = cx.text.get("Search apps, files and sums", size, false, r.w - 80.0 * f);
            c.mask(&m, left, mid - m.h as f32 / 2.0, ink.alpha(0.38));
        } else {
            // Keep the end in sight: that is where people type.
            let room = r.w - 80.0 * f;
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
            c.rrect(Rect::new(end + f, mid - 12.0 * f, 2.0 * f, 24.0 * f), f, Color::rgb(0x4a90f0));
        }

        if rows > 0.01 {
            c.rrect(Rect::new(r.x, r.y + FIELD * f, r.w, 1.0), 0.0, ink.alpha(0.1));
        }
        let top = r.y + (FIELD + 6.0) * f;
        let visible = r.bottom() - 4.0 * f;
        if !self.rows.is_empty() {
            let y = top + self.mark.value * ROW * f;
            if y + ROW * f <= visible + 6.0 * f {
                c.rrect(
                    Rect::new(r.x + 8.0 * f, y + f, r.w - 16.0 * f, (ROW - 2.0) * f),
                    10.0 * f,
                    ink.alpha(0.12),
                );
            }
        }
        for (i, row) in self.rows.iter().enumerate() {
            let y = top + i as f32 * ROW * f;
            // Rows fade in as the panel reaches them.
            let a = ((visible - y) / (ROW * f)).clamp(0.0, 1.0);
            if a <= 0.05 {
                break;
            }
            let pic = Rect::new(r.x + 18.0 * f, y + 8.0 * f, 30.0 * f, 30.0 * f);
            match &row.act {
                Do::Open(t) => cx.draw_icon(&mut c, t, &row.title, pic, a),
                other => {
                    let sum = matches!(other, Do::Copy(_));
                    let tone = Color::rgb(if sum { 0xe08a3c } else { 0x4a7fe0 });
                    c.rrect(pic.grow(-2.0 * f), 7.0 * f, tone.alpha(a));
                    let m = cx.text.get(if sum { "=" } else { "?" }, 16.0 * f, true, 40.0 * f);
                    c.mask(
                        &m,
                        pic.x + (pic.w - m.w as f32) / 2.0,
                        pic.y + (pic.h - m.h as f32) / 2.0,
                        Color::WHITE.alpha(a),
                    );
                }
            }
            let d = cx.text.get(&row.detail, 12.0 * f, false, 170.0 * f);
            let t = cx.text.get(&row.title, 15.0 * f, false, r.w - 100.0 * f - d.w as f32);
            let line = y + ROW * f / 2.0;
            c.mask(&t, r.x + 60.0 * f, line - t.h as f32 / 2.0, ink.alpha(a));
            c.mask(&d, r.right() - 22.0 * f - d.w as f32, line - d.h as f32 / 2.0, ink.alpha(0.5 * a));
        }
        let drop = ((1.0 - show) * -10.0 * f) as i32;
        self.surf.present(self.pos.0, self.pos.1 + drop, show);
        self.dirty = false;
    }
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
