//! The control centre: network, dark mode, dock switches, volume and battery.

use crate::{
    apps,
    bar::{battery, net, speaker},
    cx::{Act, Cx},
    menu::ACCENT,
    sheet::Sheet,
    worker::{Net, Sound, Status},
};
use taranga_core::motion::Spring;
use taranga_paint::{Canvas, Color, Rect};
use windows::{
    core::{w, Result},
    Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture, VK_ESCAPE},
};

const WIDTH: f32 = 316.0;
const PAD: f32 = 12.0;
const TILE: f32 = 58.0;
const SLIDER: f32 = 72.0;
const POWER: f32 = 48.0;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Part {
    Net,
    Dark,
    AutoHide,
    Taskbar,
    Mute,
    Slider,
    Battery,
}

const TILES: [Part; 4] = [Part::Net, Part::Dark, Part::AutoHide, Part::Taskbar];

pub struct Panel {
    pub sheet: Sheet,
    pub status: Status,
    hot: Option<Part>,
    dragging: bool,
    /// How full the slider looks; follows the real volume.
    level: Spring,
    /// How switched on each tile looks.
    lit: [Spring; 4],
}

impl Panel {
    pub fn new() -> Result<Self> {
        Ok(Self {
            sheet: Sheet::new(w!("Taranga Control Centre"))?,
            status: Status::default(),
            hot: None,
            dragging: false,
            level: Spring::new(0.0, 0.16, 1.0),
            lit: [Spring::new(0.0, 0.2, 1.0); 4],
        })
    }

    pub fn news(&mut self, s: Status) {
        // While the slider is held, the hand knows better than an old report.
        let volume = if self.dragging { self.status.volume } else { s.volume };
        self.status = Status { volume, ..s };
        self.level.target = self.status.volume.unwrap_or(0) as f32 / 100.0;
        self.sheet.dirty = true;
    }

    fn on(&self, cx: &Cx, p: Part) -> bool {
        match p {
            Part::Net => self.status.net != Net::None,
            Part::Dark => cx.dark,
            Part::AutoHide => cx.cfg.auto_hide,
            Part::Taskbar => cx.cfg.hide_taskbar,
            _ => false,
        }
    }

    pub fn open(&mut self, cx: &mut Cx, x: i32, y: i32) {
        let f = cx.scale;
        let mut h = PAD + 2.0 * (TILE + 10.0);
        for (there, tall) in [(self.status.volume.is_some(), SLIDER), (self.status.battery.is_some(), POWER)]
        {
            if there {
                h += tall + 10.0;
            }
        }
        for (i, p) in TILES.into_iter().enumerate() {
            self.lit[i].snap(self.on(cx, p) as u8 as f32);
        }
        self.level.snap(self.level.target);
        self.hot = None;
        self.sheet.open(cx, x - (WIDTH * f) as i32, y, WIDTH * f, (h + PAD - 10.0) * f, false);
        self.paint(cx);
        self.sheet.appear();
    }

    /// The parts and where they are inside the window.
    fn parts(&self, cx: &Cx) -> Vec<(Part, Rect)> {
        let (f, g) = (cx.scale, self.sheet.glass(cx));
        let w = (WIDTH - 2.0 * PAD - 10.0) / 2.0;
        let at = |x: f32, y: f32, w: f32, h: f32| Rect::new(g.x + x * f, g.y + y * f, w * f, h * f);
        let mut all: Vec<_> = TILES
            .into_iter()
            .enumerate()
            .map(|(i, p)| {
                let (col, row) = ((i % 2) as f32, (i / 2) as f32);
                (p, at(PAD + col * (w + 10.0), PAD + row * (TILE + 10.0), w, TILE))
            })
            .collect();
        let mut y = PAD + 2.0 * (TILE + 10.0);
        if self.status.volume.is_some() {
            all.push((Part::Mute, at(PAD + 6.0, y + 30.0, 34.0, 34.0)));
            all.push((Part::Slider, at(PAD + 44.0, y + 30.0, WIDTH - 2.0 * PAD - 58.0, 34.0)));
            y += SLIDER + 10.0;
        }
        if self.status.battery.is_some() {
            all.push((Part::Battery, at(PAD, y, WIDTH - 2.0 * PAD, POWER)));
        }
        all
    }

    fn at(&self, cx: &Cx, x: i32, y: i32) -> Option<(Part, Rect)> {
        self.parts(cx).into_iter().find(|(_, r)| r.contains(x as f32, y as f32))
    }

    pub fn moved(&mut self, cx: &Cx, x: i32, y: i32) {
        if self.dragging {
            return self.drag(cx, x);
        }
        let hot = self.at(cx, x, y).map(|p| p.0);
        if hot != self.hot {
            self.hot = hot;
            self.sheet.dirty = true;
        }
    }

    pub fn left(&mut self) {
        self.hot = None;
        self.sheet.dirty = true;
    }

    pub fn down(&mut self, cx: &Cx, x: i32, y: i32) {
        if let Some((Part::Slider, _)) = self.at(cx, x, y) {
            self.dragging = true;
            unsafe {
                SetCapture(self.sheet.surf.hwnd);
            }
            self.drag(cx, x);
        }
    }

    fn drag(&mut self, cx: &Cx, x: i32) {
        let Some((_, r)) = self.parts(cx).into_iter().find(|p| p.0 == Part::Slider) else { return };
        let v = (((x as f32 - r.x) / r.w).clamp(0.0, 1.0) * 100.0).round() as u8;
        if self.status.volume != Some(v) {
            self.status.volume = Some(v);
            self.status.muted = false;
            self.level.snap(v as f32 / 100.0);
            self.sheet.dirty = true;
            cx.workers.sound(Sound::Set(v));
        }
    }

    pub fn click(&mut self, cx: &Cx, x: i32, y: i32) -> Option<Act> {
        if std::mem::take(&mut self.dragging) {
            unsafe {
                let _ = ReleaseCapture();
            }
            return None;
        }
        match self.at(cx, x, y)?.0 {
            Part::Net => {
                self.sheet.close();
                apps::open("ms-availablenetworks:");
            }
            Part::Battery => {
                self.sheet.close();
                apps::open("ms-settings:batterysaver");
            }
            Part::Dark => return Some(Act::Dark),
            Part::AutoHide => return Some(Act::AutoHide),
            Part::Taskbar => return Some(Act::HideTaskbar),
            Part::Mute => cx.workers.sound(Sound::ToggleMute),
            Part::Slider => {}
        }
        None
    }

    pub fn wheel(&mut self, cx: &Cx, by: i32) {
        cx.workers.sound(Sound::Change(if by > 0 { 2 } else { -2 }));
    }

    pub fn key(&mut self, key: u16) {
        if key == VK_ESCAPE.0 {
            self.sheet.close();
        }
    }

    pub fn step(&mut self, dt: f32, cx: &Cx) -> bool {
        let mut busy = self.sheet.step(dt, cx);
        for (i, p) in TILES.into_iter().enumerate() {
            self.lit[i].target = self.on(cx, p) as u8 as f32;
        }
        for s in self.lit.iter_mut().chain([&mut self.level]) {
            if cx.calm && !s.at_rest() {
                s.snap(s.target);
                self.sheet.dirty = true;
            }
            busy |= s.step(dt);
        }
        busy && self.sheet.surf.visible
    }

    pub fn paint(&mut self, cx: &mut Cx) {
        let parts = self.parts(cx);
        let (s, hot) = (self.status, self.hot);
        let level = self.level.value.clamp(0.0, 1.0);
        let lit = self.lit.map(|l| l.value.clamp(0.0, 1.0));
        let on = TILES.map(|p| self.on(cx, p));
        self.sheet.paint(cx, 20.0 * cx.scale, |c, cx, _| {
            let f = cx.scale;
            let ink = cx.ink();
            let card = |c: &mut Canvas, r: Rect, hot: bool| {
                let base = if cx.dark { 0.09 } else { 0.42 };
                c.rrect(r, 14.0 * f, Color::WHITE.alpha(base + if hot { 0.07 } else { 0.0 }));
                c.outline(r, 14.0 * f, 1.0, Color::WHITE.alpha(0.09));
            };
            // Backgrounds first; the closure borrows the settings.
            for (p, r) in &parts {
                match p {
                    Part::Mute | Part::Slider => {}
                    _ => card(c, *r, hot == Some(*p)),
                }
            }
            if let Some((_, m)) = parts.iter().find(|p| p.0 == Part::Mute) {
                let r = Rect::new(m.x - 6.0 * f, m.y - 30.0 * f, (WIDTH - 2.0 * PAD) * f, SLIDER * f);
                card(c, r, false);
            }
            for (p, r) in &parts {
                let mid = r.y + r.h / 2.0;
                match p {
                    Part::Net | Part::Dark | Part::AutoHide | Part::Taskbar => {
                        let i = TILES.iter().position(|t| t == p).unwrap_or(0);
                        let o = (r.x + 28.0 * f, mid);
                        c.circle(o, 16.0 * f, ink.alpha(0.13).mix(ACCENT, lit[i]));
                        glyph(c, *p, o, f, s.net, ink.mix(Color::WHITE, lit[i]));
                        let (name, state) = match p {
                            Part::Net => match s.net {
                                Net::Wifi(_) => ("Wi-Fi", "Connected"),
                                Net::Cable => ("Network", "Cable"),
                                Net::None => ("Network", "Offline"),
                            },
                            Part::Dark => ("Dark mode", if on[i] { "On" } else { "Off" }),
                            Part::AutoHide => ("Dock", if on[i] { "Hides itself" } else { "Always shown" }),
                            _ => ("Taskbar", if on[i] { "Hidden" } else { "Shown" }),
                        };
                        let room = r.w - 62.0 * f;
                        let a = cx.text.get(name, 13.0 * f, true, room);
                        let b = cx.text.get(state, 11.5 * f, false, room);
                        let top = mid - (a.h + b.h) as f32 / 2.0;
                        c.mask(&a, r.x + 53.0 * f, top, ink);
                        c.mask(&b, r.x + 53.0 * f, top + a.h as f32, ink.alpha(0.62));
                    }
                    Part::Mute => {
                        let m = cx.text.get("Sound", 13.0 * f, true, 200.0 * f);
                        c.mask(&m, r.x + 6.0 * f, r.y - 22.0 * f, ink);
                        let value =
                            if s.muted { "Muted".into() } else { format!("{}%", s.volume.unwrap_or(0)) };
                        let v = cx.text.get(&value, 12.0 * f, false, 90.0 * f);
                        let end = r.x + (WIDTH - 2.0 * PAD - 20.0) * f;
                        c.mask(&v, end - v.w as f32, r.y - 21.0 * f, ink.alpha(0.62));
                        if hot == Some(Part::Mute) {
                            c.circle((r.x + r.w / 2.0, mid), 15.0 * f, ink.alpha(0.12));
                        }
                        speaker(c, (r.x + r.w / 2.0, mid), f, s.volume.unwrap_or(0), s.muted, ink);
                    }
                    Part::Slider => {
                        let knob = 9.0 * f;
                        let track = Rect::new(r.x, mid - 3.0 * f, r.w, 6.0 * f);
                        c.rrect(track, 3.0 * f, ink.alpha(0.17));
                        let x = r.x + knob + (r.w - 2.0 * knob) * level;
                        let tone = if s.muted { ink.alpha(0.35) } else { ACCENT };
                        c.rrect(Rect { w: x - r.x, ..track }, 3.0 * f, tone);
                        let k = Rect::new(x - knob, mid - knob, 2.0 * knob, 2.0 * knob);
                        c.shadow(k, knob, 5.0 * f, 1.5 * f, Color::BLACK.alpha(0.35));
                        c.circle((x, mid), knob, Color::WHITE);
                    }
                    Part::Battery => {
                        let level = s.battery.unwrap_or(0);
                        battery(c, (r.x + 30.0 * f, mid), f * 1.1, level, s.charging, ink);
                        let m = cx.text.get("Battery", 13.0 * f, true, 120.0 * f);
                        c.mask(&m, r.x + 53.0 * f, mid - m.h as f32 / 2.0, ink);
                        let how = if s.charging { "plugged in" } else { "on battery" };
                        let m = cx.text.get(&format!("{level}%, {how}"), 12.0 * f, false, 160.0 * f);
                        c.mask(
                            &m,
                            r.right() - 14.0 * f - m.w as f32,
                            mid - m.h as f32 / 2.0,
                            ink.alpha(0.62),
                        );
                    }
                }
            }
        });
    }
}

fn glyph(c: &mut Canvas, p: Part, o: (f32, f32), f: f32, n: Net, ink: Color) {
    let screen = Rect::new(o.0 - 8.0 * f, o.1 - 6.0 * f, 16.0 * f, 12.0 * f);
    match p {
        Part::Net => net(c, o, f, n, ink),
        // A disc, half of it filled.
        Part::Dark => {
            let r = 6.6 * f;
            let bounds = Rect::new(o.0 - r, o.1 - r, 2.0 * r, 2.0 * r);
            c.arc(o, r, 1.5 * f, 0.0, std::f32::consts::PI, ink);
            c.shape(bounds, ink, |x, y| ((x - o.0).hypot(y - o.1) - r).max(o.0 - x));
        }
        Part::AutoHide => {
            c.outline(screen, 2.6 * f, 1.5 * f, ink);
            c.rrect(Rect::new(o.0 - 4.5 * f, o.1 + 1.0 * f, 9.0 * f, 2.6 * f), 1.2 * f, ink);
        }
        _ => {
            c.outline(screen, 2.6 * f, 1.5 * f, ink);
            c.line((o.0 - 5.6 * f, o.1 + 2.6 * f), (o.0 + 5.6 * f, o.1 + 2.6 * f), 1.4 * f, ink.alpha(0.6));
        }
    }
}
