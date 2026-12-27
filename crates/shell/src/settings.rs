//! The settings window: everything in the settings file, with switches and sliders.
//! Changes take effect at once; there is nothing to confirm.

use crate::{
    cx::{Act, Cx, Material},
    glyph,
    sheet::Sheet,
    update::{self, VERSION},
    win::{self, Event},
};
use flow_core::{
    config::{Look, Motion, ICON_MAX, ICON_MIN, WAVE},
    motion::Spring,
};
use flow_paint::{Canvas, Color, Rect};
use windows::{
    core::{w, Result},
    Win32::UI::Input::KeyboardAndMouse::*,
};

const WIDTH: f32 = 640.0;
const HEIGHT: f32 = 354.0;
const SIDE: f32 = 168.0;
const PAD: f32 = 20.0;
const ROW: f32 = 54.0;
const TOP: f32 = 62.0;
const BLUE: Color = Color::rgb(0x0a84ff);
const GREEN: Color = Color::rgb(0x34c759);
/// The magnification at the right end of the slider.
const WAVE_MAX: f32 = 2.2;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Tab {
    Looks,
    Dock,
    Bar,
    Windows,
    Corners,
    General,
}

const TABS: [(Tab, &str); 6] = [
    (Tab::Looks, "Appearance"),
    (Tab::Dock, "Dock"),
    (Tab::Bar, "Menu Bar"),
    (Tab::Windows, "Windows"),
    (Tab::Corners, "Hot Corners"),
    (Tab::General, "General"),
];

#[derive(Clone, Copy, Debug, PartialEq)]
enum Slide {
    Glass,
    Size,
    Wave,
}

enum Control {
    Switch(Act, bool),
    /// Where it stands from 0 to 1, and in words.
    Slider(Slide, f32, String),
    /// With what they say, and whether they are the choice that holds now.
    Buttons(Vec<(Act, &'static str, bool)>),
}

struct Row {
    label: &'static str,
    note: String,
    control: Control,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Part {
    Close,
    Head,
    Tab(Tab),
    Switch(Act),
    Slider(Slide),
    Button(Act),
}

pub struct Settings {
    pub sheet: Sheet,
    tab: Tab,
    hot: Option<Part>,
    /// The slider that is held, or the head, with where it was taken.
    held: Option<(Part, i32, i32)>,
    knobs: [Spring; 5],
    /// Asked before when the reset button was pressed.
    sure: bool,
    login: bool,
}

impl Settings {
    pub fn new() -> Result<Self> {
        let sheet = Sheet::new(w!("Windows Flow Settings"), Material::Thick)?;
        sheet.surf.as_program();
        Ok(Self {
            sheet,
            tab: Tab::Looks,
            hot: None,
            held: None,
            knobs: std::array::from_fn(|_| Spring::new(0.0, 0.2, 1.0)),
            sure: false,
            login: false,
        })
    }

    pub fn open(&mut self, cx: &mut Cx, login: bool) {
        self.login = login;
        if !self.sheet.open {
            let (w, h) = (WIDTH * cx.scale, HEIGHT * cx.scale);
            let s = cx.screen;
            let x = (s.left + s.right - w as i32) / 2;
            let y = s.top + ((s.bottom - s.top - h as i32) as f32 * 0.4) as i32;
            self.hot = None;
            self.held = None;
            self.sure = false;
            self.sheet.open(cx, x, y, w, h, false);
        }
        self.settle(cx);
        self.paint(cx);
        self.sheet.appear();
    }

    /// Something was changed, here or elsewhere.
    pub fn refresh(&mut self, login: bool) {
        self.login = login;
        self.sheet.dirty = self.sheet.open;
    }

    fn rows(&self, cx: &Cx) -> Vec<Row> {
        let c = &cx.cfg;
        let switch =
            |label, note: &str, act, on| Row { label, note: note.into(), control: Control::Switch(act, on) };
        match self.tab {
            Tab::Looks => vec![
                Row {
                    label: "Appearance",
                    note: "Automatic: as Windows is".into(),
                    control: Control::Buttons(vec![
                        (Act::LookAuto, "Automatic", c.look == Look::Auto),
                        (Act::LookLight, "Light", c.look == Look::Light),
                        (Act::LookDark, "Dark", c.look == Look::Dark),
                    ]),
                },
                Row {
                    label: "Liquid Glass",
                    note: "Clear to tinted".into(),
                    control: Control::Slider(Slide::Glass, c.glass, format!("{:.0}%", c.glass * 100.0)),
                },
                Row {
                    label: "Animations",
                    note: match (c.motion, cx.windows_calm) {
                        (Motion::Auto, true) => "Off, because they are off in Windows".into(),
                        (Motion::Auto, false) => "Automatic: as Windows is".into(),
                        _ => String::new(),
                    },
                    control: Control::Buttons(vec![
                        (Act::MotionAuto, "Automatic", c.motion == Motion::Auto),
                        (Act::MotionOn, "On", c.motion == Motion::On),
                        (Act::MotionOff, "Off", c.motion == Motion::Off),
                    ]),
                },
            ],
            Tab::Dock => {
                let size = (c.icon_size - ICON_MIN) / (ICON_MAX - ICON_MIN);
                let wave = (c.magnify - 1.0) / (WAVE_MAX - 1.0);
                let grown = if c.magnify > 1.0 { format!("{:.1}\u{d7}", c.magnify) } else { "Off".into() };
                vec![
                    Row {
                        label: "Size",
                        note: String::new(),
                        control: Control::Slider(Slide::Size, size, format!("{:.0}", c.icon_size)),
                    },
                    Row {
                        label: "Magnification",
                        note: String::new(),
                        control: Control::Slider(Slide::Wave, wave, grown),
                    },
                    switch(
                        "Hide automatically",
                        "Comes back at the foot of the screen",
                        Act::AutoHide,
                        c.auto_hide,
                    ),
                    switch(
                        "Minimise into dock icon",
                        "Windows flow into the dock and out",
                        Act::Genie,
                        c.genie,
                    ),
                ]
            }
            Tab::Bar => {
                let wave = c.mark.as_deref() == Some(WAVE);
                let pictures = vec![
                    (Act::WindowsMark, "Windows", c.mark.is_none()),
                    (Act::WaveMark, "Wave", wave),
                    (Act::ChooseMark, "Choose\u{2026}", c.mark.is_some() && !wave),
                ];
                vec![
                    switch(
                        "Show menu bar",
                        "Without it, right-click the line in the dock",
                        Act::MenuBar,
                        c.menu_bar,
                    ),
                    switch("24-hour clock", "", Act::Clock24, c.clock_24h),
                    switch(
                        "Live activities",
                        "What is playing, beside the symbols",
                        Act::LiveActivities,
                        c.live,
                    ),
                    switch("Battery percentage", "", Act::BatteryPercent, c.battery_percent),
                    Row { label: "Corner picture", note: String::new(), control: Control::Buttons(pictures) },
                ]
            }
            Tab::Windows => vec![
                switch(
                    "Full screen when maximised",
                    "Dock and menu bar wait at the edges",
                    Act::FullScreen,
                    c.full_screen,
                ),
                switch("App switcher", "Alt+Tab shows programs, as on macOS", Act::Switcher, c.switcher),
                switch(
                    "Hide Windows taskbar",
                    "It returns when Windows Flow ends",
                    Act::HideTaskbar,
                    c.hide_taskbar,
                ),
                Row {
                    label: "Everything else",
                    note: "Display, sound, network, accounts".into(),
                    control: Control::Buttons(vec![(Act::SystemSettings, "Windows Settings\u{2026}", false)]),
                },
            ],
            Tab::Corners => {
                let names = ["Top left", "Top right", "Bottom left", "Bottom right"];
                let acts = [Act::Corner0, Act::Corner1, Act::Corner2, Act::Corner3];
                let row = |i: usize| Row {
                    label: names[i],
                    note: if i == 0 { "Click a button to change what it does".into() } else { String::new() },
                    control: Control::Buttons(vec![(acts[i], c.corners[i].label(), false)]),
                };
                (0..4).map(row).collect()
            }
            Tab::General => {
                let mut all = vec![
                    switch("Open at login", "", Act::Login, self.login),
                    switch(
                        "Find files in search",
                        "Names only, in your own folders",
                        Act::SearchFiles,
                        c.search_files,
                    ),
                ];
                if update::possible() {
                    all.push(switch(
                        "Update automatically",
                        "While you are away",
                        Act::AutoUpdate,
                        c.auto_update,
                    ));
                }
                let mut last =
                    vec![(Act::Reset, if self.sure { "Click Again to Reset" } else { "Reset All" }, false)];
                if update::possible() {
                    last.push((Act::CheckUpdate, "Check for Updates", false));
                }
                all.push(Row {
                    label: "Windows Flow",
                    note: format!("Version {VERSION}"),
                    control: Control::Buttons(last),
                });
                all
            }
        }
    }

    /// The row with number `i`, in window pixels.
    fn row(&self, cx: &Cx, i: usize) -> Rect {
        let (f, g) = (cx.scale, self.sheet.glass(cx));
        let x = g.x + (SIDE + PAD) * f;
        Rect::new(x, g.y + (TOP + ROW * i as f32) * f, g.right() - PAD * f - x, ROW * f)
    }

    fn track(r: &Rect, f: f32) -> Rect {
        Rect::new(r.x + r.w * 0.36, r.y + r.h / 2.0 - 2.0 * f, r.w * 0.64 - 66.0 * f, 4.0 * f)
    }

    fn parts(&self, cx: &mut Cx) -> Vec<(Part, Rect)> {
        let (f, g) = (cx.scale, self.sheet.glass(cx));
        let mut all = vec![(Part::Close, Rect::new(g.x + 14.0 * f, g.y + 14.0 * f, 20.0 * f, 20.0 * f))];
        for (i, (t, _)) in TABS.iter().enumerate() {
            let y = g.y + (TOP - 4.0 + 34.0 * i as f32) * f;
            all.push((Part::Tab(*t), Rect::new(g.x + 10.0 * f, y, (SIDE - 20.0) * f, 32.0 * f)));
        }
        for (i, row) in self.rows(cx).iter().enumerate() {
            let r = self.row(cx, i);
            let mid = r.y + r.h / 2.0;
            match &row.control {
                Control::Switch(a, _) => all.push((
                    Part::Switch(*a),
                    Rect::new(r.right() - 54.0 * f, mid - 12.0 * f, 42.0 * f, 24.0 * f),
                )),
                Control::Slider(s, ..) => {
                    let t = Self::track(&r, f);
                    all.push((Part::Slider(*s), t.grow(11.0 * f)));
                }
                Control::Buttons(b) => {
                    let mut x = r.right() - 12.0 * f;
                    for (a, text, _) in b.iter().rev() {
                        let w = cx.text.get(text, 13.0 * f, false, 260.0 * f).w as f32 + 24.0 * f;
                        x -= w;
                        all.push((Part::Button(*a), Rect::new(x, mid - 14.0 * f, w, 28.0 * f)));
                        x -= 8.0 * f;
                    }
                }
            }
        }
        all.push((Part::Head, Rect::new(g.x, g.y, g.w, (TOP - 10.0) * f)));
        all
    }

    fn at(&self, cx: &mut Cx, x: i32, y: i32) -> Option<Part> {
        self.parts(cx).into_iter().find(|p| p.1.contains(x as f32, y as f32)).map(|p| p.0)
    }

    /// Put the switches where they belong without a movement.
    fn settle(&mut self, cx: &Cx) {
        let on = Self::switches(&self.rows(cx));
        for (k, on) in self.knobs.iter_mut().zip(on) {
            k.snap(on);
        }
    }

    fn switches(rows: &[Row]) -> [f32; 5] {
        std::array::from_fn(|i| match rows.get(i) {
            Some(Row { control: Control::Switch(_, true), .. }) => 1.0,
            _ => 0.0,
        })
    }

    pub fn step(&mut self, dt: f32, cx: &Cx) -> bool {
        let mut busy = self.sheet.step(dt, cx);
        if self.sheet.open {
            let on = Self::switches(&self.rows(cx));
            for (k, on) in self.knobs.iter_mut().zip(on) {
                if k.target != on {
                    if cx.calm {
                        k.snap(on)
                    } else {
                        k.target = on
                    }
                }
                if k.step(dt) {
                    busy = true;
                    self.sheet.dirty = true;
                }
            }
        }
        busy
    }

    pub fn left(&mut self) {
        if self.held.is_none() && self.hot.take().is_some() {
            self.sheet.dirty = true;
        }
    }

    /// True when a slider changed a setting.
    pub fn moved(&mut self, cx: &mut Cx, x: i32, y: i32) -> bool {
        match self.held {
            Some((Part::Head, x0, y0)) => {
                self.sheet.shift(cx, x - x0, y - y0);
                false
            }
            Some((Part::Slider(s), ..)) => self.slide(cx, s, x),
            _ => {
                let hot = self.at(cx, x, y);
                if hot != self.hot {
                    self.hot = hot;
                    self.sheet.dirty = true;
                }
                false
            }
        }
    }

    pub fn down(&mut self, cx: &mut Cx, x: i32, y: i32) -> bool {
        let part = self.at(cx, x, y);
        let Some(p @ (Part::Head | Part::Slider(_))) = part else { return false };
        self.held = Some((p, x, y));
        unsafe {
            SetCapture(self.sheet.surf.hwnd);
        }
        if let Part::Slider(s) = p {
            self.slide(cx, s, x)
        } else {
            false
        }
    }

    fn slide(&mut self, cx: &mut Cx, s: Slide, x: i32) -> bool {
        let Some((_, r)) = self.parts(cx).into_iter().find(|p| p.0 == Part::Slider(s)) else { return false };
        let t = r.grow(-11.0 * cx.scale);
        let v = ((x as f32 - t.x) / t.w).clamp(0.0, 1.0);
        let c = &mut cx.cfg;
        let before = (c.icon_size, c.magnify, c.glass);
        match s {
            Slide::Glass => {
                c.glass = (v * 20.0).round() / 20.0;
                if c.glass != before.2 {
                    win::push(Event::Look);
                }
                self.sheet.dirty = true;
                return false;
            }
            Slide::Size => c.icon_size = (ICON_MIN + v * (ICON_MAX - ICON_MIN)).round(),
            Slide::Wave => {
                let wave = ((1.0 + v * (WAVE_MAX - 1.0)) * 10.0).round() / 10.0;
                c.magnify = wave;
            }
        }
        self.sheet.dirty = true;
        before != (c.icon_size, c.magnify, c.glass)
    }

    /// What was let go of or clicked.
    pub fn click(&mut self, cx: &mut Cx, x: i32, y: i32) -> Option<Act> {
        if self.held.take().is_some() {
            unsafe {
                let _ = ReleaseCapture();
            }
            self.sheet.dirty = true;
            return None;
        }
        let part = self.at(cx, x, y);
        let sure = std::mem::take(&mut self.sure);
        self.sheet.dirty = true;
        match part? {
            Part::Close => self.sheet.close(),
            Part::Tab(t) => {
                self.tab = t;
                self.settle(cx);
            }
            Part::Button(Act::Reset) if !sure => self.sure = true,
            Part::Switch(a) | Part::Button(a) => return Some(a),
            Part::Head | Part::Slider(_) => {}
        }
        None
    }

    pub fn key(&mut self, cx: &Cx, key: u16) {
        let n = TABS.iter().position(|t| t.0 == self.tab).unwrap_or(0);
        let next = match VIRTUAL_KEY(key) {
            VK_ESCAPE => return self.sheet.close(),
            VK_UP => n.saturating_sub(1),
            VK_DOWN => (n + 1).min(TABS.len() - 1),
            _ => return,
        };
        self.tab = TABS[next].0;
        self.sure = false;
        self.settle(cx);
        self.sheet.dirty = true;
    }

    pub fn paint(&mut self, cx: &mut Cx) {
        let (parts, rows) = (self.parts(cx), self.rows(cx));
        let places: Vec<Rect> = (0..rows.len()).map(|i| self.row(cx, i)).collect();
        let (hot, held, tab, sure) = (self.hot, self.held.map(|h| h.0), self.tab, self.sure);
        let knobs = self.knobs.map(|k| k.value.clamp(0.0, 1.0));
        self.sheet.paint(cx, Some(20.0 * cx.scale), |c, cx, _, g| {
            let f = cx.scale;
            let ink = cx.ink();
            c.rrect(Rect::new(g.x + SIDE * f, g.y, 1.0f32.max(f * 0.8), g.h), 0.0, ink.alpha(0.09));
            let name = TABS.iter().find(|t| t.0 == tab).map_or("", |t| t.1);
            let m = cx.text.get(name, 17.0 * f, true, 300.0 * f);
            c.mask(&m, g.x + (SIDE + PAD) * f, g.y + 22.0 * f, ink);

            // The rows lie on one card.
            if let (Some(a), Some(b)) = (places.first(), places.last()) {
                c.rrect(Rect { h: b.bottom() - a.y, ..*a }, 12.0 * f, ink.alpha(0.055));
            }
            for (i, (row, r)) in rows.iter().zip(&places).enumerate() {
                let x = r.x + 14.0 * f;
                if i > 0 {
                    c.rrect(Rect::new(x, r.y, r.w - 28.0 * f, 1.0), 0.0, ink.alpha(0.09));
                }
                let mid = r.y + r.h / 2.0;
                let m = cx.text.get(row.label, 13.5 * f, false, r.w * 0.6);
                if row.note.is_empty() {
                    c.mask(&m, x, mid - m.h as f32 / 2.0, ink);
                } else {
                    let n = cx.text.get(&row.note, 11.5 * f, false, r.w * 0.6);
                    let top = mid - (m.h + n.h) as f32 / 2.0;
                    c.mask(&m, x, top, ink);
                    c.mask(&n, x, top + m.h as f32, ink.alpha(0.55));
                }
                if let Control::Slider(s, v, words) = &row.control {
                    let t = Settings::track(r, f);
                    c.rrect(t, t.h / 2.0, ink.alpha(0.16));
                    let at = t.x + t.w * v.clamp(0.0, 1.0);
                    c.rrect(Rect { w: at - t.x, ..t }, t.h / 2.0, BLUE);
                    let big = if held == Some(Part::Slider(*s)) { 10.5 } else { 9.5 };
                    let o = (at, t.y + t.h / 2.0);
                    let knob = Rect::new(o.0 - big * f, o.1 - big * f, 2.0 * big * f, 2.0 * big * f);
                    c.shadow(knob, big * f, 4.0 * f, 1.0 * f, Color::BLACK.alpha(0.3));
                    c.circle(o, big * f, Color::WHITE);
                    let m = cx.text.get(words, 12.5 * f, false, 60.0 * f);
                    c.mask(&m, r.right() - 14.0 * f - m.w as f32, mid - m.h as f32 / 2.0, ink.alpha(0.65));
                }
            }

            let switch = |c: &mut Canvas, r: &Rect, k: f32| {
                c.rrect(*r, r.h / 2.0, ink.alpha(0.18 * (1.0 - k)));
                c.rrect(*r, r.h / 2.0, GREEN.alpha(k));
                let o = (r.x + r.h / 2.0 + (r.w - r.h) * k, r.y + r.h / 2.0);
                c.circle((o.0, o.1 + 0.8 * f), r.h / 2.0 - 1.6 * f, Color::BLACK.alpha(0.16));
                c.circle(o, r.h / 2.0 - 2.0 * f, Color::WHITE);
            };
            for (p, r) in &parts {
                let o = (r.x + r.w / 2.0, r.y + r.h / 2.0);
                let over = hot == Some(*p);
                match p {
                    Part::Close => {
                        c.circle(o, 6.5 * f, Color::rgb(0xff5f57));
                        if over {
                            let (d, dark) = (2.3 * f, Color::rgb(0x7a0b05));
                            c.line((o.0 - d, o.1 - d), (o.0 + d, o.1 + d), 1.3 * f, dark);
                            c.line((o.0 - d, o.1 + d), (o.0 + d, o.1 - d), 1.3 * f, dark);
                        }
                    }
                    Part::Tab(t) => {
                        let on = *t == tab;
                        if on || over {
                            c.rrect(*r, 9.0 * f, if on { BLUE } else { ink.alpha(0.07) });
                        }
                        let tone = if on { Color::WHITE } else { ink };
                        let at = (r.x + 19.0 * f, o.1);
                        match t {
                            Tab::Looks => glyph::contrast(c, at, f * 0.95, tone),
                            Tab::Dock => glyph::dock(c, at, f * 0.85, tone),
                            Tab::Bar => {
                                let r = Rect::new(at.0 - 7.5 * f, at.1 - 6.0 * f, 15.0 * f, 12.0 * f);
                                c.outline(r, 2.8 * f, 1.3 * f, tone);
                                c.rrect(Rect { h: 3.6 * f, ..r }, 1.8 * f, tone);
                            }
                            Tab::Windows => glyph::sheets(c, at, f * 0.85, tone),
                            Tab::Corners => {
                                let r = Rect::new(at.0 - 7.5 * f, at.1 - 6.0 * f, 15.0 * f, 12.0 * f);
                                c.outline(r, 2.8 * f, 1.3 * f, tone);
                                c.circle((r.right() - 3.4 * f, r.y + 3.4 * f), 2.0 * f, tone);
                            }
                            Tab::General => glyph::switches(c, at, f, tone),
                        }
                        let name = TABS.iter().find(|q| q.0 == *t).map_or("", |q| q.1);
                        let m = cx.text.get(name, 13.5 * f, on, r.w);
                        c.mask(&m, r.x + 38.0 * f, o.1 - m.h as f32 / 2.0, tone);
                    }
                    Part::Switch(a) => {
                        let i =
                            rows.iter().position(|r| matches!(&r.control, Control::Switch(b, _) if b == a));
                        switch(c, r, i.map_or(0.0, |i| knobs[i]));
                    }
                    Part::Button(a) => {
                        let text = rows.iter().find_map(|r| match &r.control {
                            Control::Buttons(b) => b.iter().find(|b| b.0 == *a).map(|b| (b.1, b.2)),
                            _ => None,
                        });
                        let warn = *a == Act::Reset && sure;
                        let (text, on) = text.unwrap_or_default();
                        let (fill, tone) = match (warn, on) {
                            (true, _) => (Color::rgb(0xff3b30), Color::WHITE),
                            (_, true) => (BLUE, Color::WHITE),
                            _ => (ink.alpha(if over { 0.16 } else { 0.10 }), ink),
                        };
                        c.rrect(*r, 8.0 * f, fill);
                        let m = cx.text.get(text, 13.0 * f, false, r.w);
                        c.mask(&m, o.0 - m.w as f32 / 2.0, o.1 - m.h as f32 / 2.0, tone);
                    }
                    Part::Head | Part::Slider(_) => {}
                }
            }
        });
    }
}
