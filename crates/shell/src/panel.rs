//! The control centre: separate pieces of glass floating on the wallpaper, on a grid of
//! four columns. White means on.

use crate::{
    apps,
    cx::{Act, Cx, Material},
    glyph,
    menu::ACCENT,
    sheet::Sheet,
    worker::{Media, Net, Sound, Status},
};
use flow_core::motion::Spring;
use flow_paint::{Canvas, Color, Rect};
use windows::{
    core::{w, Result},
    Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture, VK_ESCAPE},
};

const CELL: f32 = 66.0;
const GAP: f32 = 12.0;
const WIDTH: f32 = 4.0 * CELL + 3.0 * GAP;
/// Room below for the name of what the pointer is on.
const CAPTION: f32 = 34.0;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Part {
    Net,
    Bluetooth,
    Cast,
    Media,
    Back,
    Play,
    Next,
    Focus,
    Dock,
    Taskbar,
    Display,
    Sound,
    Mute,
    Dark,
    Calculator,
    Timer,
    Capture,
}

impl Part {
    fn name(self) -> &'static str {
        match self {
            Part::Bluetooth => "Bluetooth",
            Part::Cast => "Cast to a screen",
            Part::Dock => "Hide dock automatically",
            Part::Taskbar => "Hide Windows taskbar",
            Part::Dark => "Dark mode",
            Part::Calculator => "Calculator",
            Part::Timer => "Timer",
            Part::Capture => "Screenshot",
            Part::Mute => "Mute",
            _ => "",
        }
    }
}

const SWITCHES: [Part; 3] = [Part::Dock, Part::Taskbar, Part::Dark];

pub struct Panel {
    pub sheet: Sheet,
    pub status: Status,
    media: Media,
    /// Brightness in percent, where Windows lets us set it.
    display: Option<u8>,
    hot: Option<Part>,
    dragging: Option<Part>,
    sound_level: Spring,
    display_level: Spring,
    lit: [Spring; 3],
}

impl Panel {
    pub fn new() -> Result<Self> {
        let level = Spring::new(0.0, 0.16, 1.0);
        Ok(Self {
            sheet: Sheet::new(w!("Windows Flow Control Centre"), Material::Dim)?,
            status: Status::default(),
            media: Media::default(),
            display: None,
            hot: None,
            dragging: None,
            sound_level: level,
            display_level: level,
            lit: [Spring::new(0.0, 0.18, 1.0); 3],
        })
    }

    pub fn news(&mut self, s: Status) {
        // While a slider is held, the hand knows better than an old report.
        let volume = if self.dragging == Some(Part::Sound) { self.status.volume } else { s.volume };
        self.status = Status { volume, ..s };
        self.sound_level.target = self.status.volume.unwrap_or(0) as f32 / 100.0;
        self.sheet.dirty = true;
    }

    /// News that is only asked for while the panel is open.
    pub fn detail(&mut self, cx: &Cx, media: Media, display: Option<u8>) {
        self.media = media;
        let grown = self.display.is_some() != display.is_some();
        if self.dragging != Some(Part::Display) {
            self.display = display;
            self.display_level.target = display.unwrap_or(0) as f32 / 100.0;
        }
        if grown && self.sheet.open {
            self.display_level.snap(self.display_level.target);
            let (w, h) = self.size(cx);
            self.sheet.resize(cx, w, h);
        }
        self.sheet.dirty = true;
    }

    fn on(&self, cx: &Cx, p: Part) -> bool {
        match p {
            Part::Dark => cx.dark,
            Part::Dock => cx.cfg.auto_hide,
            Part::Taskbar => cx.cfg.hide_taskbar,
            _ => false,
        }
    }

    fn size(&self, cx: &Cx) -> (f32, f32) {
        let rows = 4 + self.display.is_some() as i32 + self.status.volume.is_some() as i32;
        let h = rows as f32 * (CELL + GAP) + CAPTION;
        (WIDTH * cx.scale, h * cx.scale)
    }

    pub fn open(&mut self, cx: &mut Cx, y: i32) {
        for (i, p) in SWITCHES.into_iter().enumerate() {
            self.lit[i].snap(self.on(cx, p) as u8 as f32);
        }
        self.sound_level.snap(self.sound_level.target);
        self.display_level.snap(self.display_level.target);
        self.hot = None;
        let (w, h) = self.size(cx);
        let x = cx.screen.right - (w + 12.0 * cx.scale) as i32;
        self.sheet.open(cx, x, y, w, h, false);
        self.paint(cx);
        self.sheet.appear();
        cx.workers.sound(Sound::Detail(true));
    }

    pub fn close(&mut self, cx: &Cx) {
        if self.sheet.open {
            self.sheet.close();
            cx.workers.sound(Sound::Detail(false));
        }
    }

    /// The parts and where they are inside the window. Buttons on a piece come before it.
    fn parts(&self, cx: &Cx) -> Vec<(Part, Rect)> {
        let (f, g) = (cx.scale, self.sheet.glass(cx));
        let at = |col: f32, row: f32, w: f32, h: f32| {
            let span = |n: f32| n * CELL + (n - 1.0) * GAP;
            let step = CELL + GAP;
            Rect::new(g.x + col * step * f, g.y + row * step * f, span(w) * f, span(h) * f)
        };
        let media = at(2.0, 0.0, 2.0, 2.0);
        let button = |i: f32| {
            Rect::new(media.x + (12.0 + i * 40.0) * f, media.bottom() - 42.0 * f, 40.0 * f, 34.0 * f)
        };
        let mut all = vec![
            (Part::Net, at(0.0, 0.0, 2.0, 1.0)),
            (Part::Bluetooth, at(0.0, 1.0, 1.0, 1.0)),
            (Part::Cast, at(1.0, 1.0, 1.0, 1.0)),
            (Part::Back, button(0.0)),
            (Part::Play, button(1.0)),
            (Part::Next, button(2.0)),
            (Part::Media, media),
            (Part::Focus, at(0.0, 2.0, 2.0, 1.0)),
            (Part::Dock, at(2.0, 2.0, 1.0, 1.0)),
            (Part::Taskbar, at(3.0, 2.0, 1.0, 1.0)),
        ];
        let mut row = 3.0;
        if self.display.is_some() {
            all.push((Part::Display, at(0.0, row, 4.0, 1.0)));
            row += 1.0;
        }
        if self.status.volume.is_some() {
            let r = at(0.0, row, 4.0, 1.0);
            all.push((Part::Mute, Rect::new(r.x + 8.0 * f, r.bottom() - 34.0 * f, 28.0 * f, 28.0 * f)));
            all.push((Part::Sound, r));
            row += 1.0;
        }
        for (i, p) in [Part::Dark, Part::Calculator, Part::Timer, Part::Capture].into_iter().enumerate() {
            all.push((p, at(i as f32, row, 1.0, 1.0)));
        }
        all
    }

    /// The bar of a slider inside its piece.
    fn track(r: &Rect, f: f32) -> Rect {
        Rect::new(r.x + 38.0 * f, r.bottom() - 24.0 * f, r.w - 76.0 * f, 8.0 * f)
    }

    fn at(&self, cx: &Cx, x: i32, y: i32) -> Option<Part> {
        self.parts(cx).into_iter().find(|(_, r)| r.contains(x as f32, y as f32)).map(|p| p.0)
    }

    pub fn moved(&mut self, cx: &Cx, x: i32, y: i32) {
        if self.dragging.is_some() {
            return self.drag(cx, x);
        }
        let hot = self.at(cx, x, y);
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
        if let Some(p @ (Part::Sound | Part::Display)) = self.at(cx, x, y) {
            self.dragging = Some(p);
            unsafe {
                SetCapture(self.sheet.surf.hwnd);
            }
            self.drag(cx, x);
        }
    }

    fn drag(&mut self, cx: &Cx, x: i32) {
        let Some(p) = self.dragging else { return };
        let Some((_, r)) = self.parts(cx).into_iter().find(|q| q.0 == p) else { return };
        let t = Self::track(&r, cx.scale);
        let v = (((x as f32 - t.x) / t.w).clamp(0.0, 1.0) * 100.0).round() as u8;
        if p == Part::Sound && self.status.volume != Some(v) {
            self.status.volume = Some(v);
            self.status.muted = false;
            self.sound_level.snap(v as f32 / 100.0);
            cx.workers.sound(Sound::Set(v));
        } else if p == Part::Display && self.display != Some(v) {
            self.display = Some(v);
            self.display_level.snap(v as f32 / 100.0);
            cx.workers.sound(Sound::Display(v));
        }
        self.sheet.dirty = true;
    }

    pub fn click(&mut self, cx: &Cx, x: i32, y: i32) -> Option<Act> {
        if self.dragging.take().is_some() {
            unsafe {
                let _ = ReleaseCapture();
            }
            return None;
        }
        let place = match self.at(cx, x, y)? {
            Part::Net => {
                self.close(cx);
                return Some(Act::WifiMenu);
            }
            Part::Dark => return Some(Act::Dark),
            Part::Dock => return Some(Act::AutoHide),
            Part::Taskbar => return Some(Act::HideTaskbar),
            Part::Mute => {
                cx.workers.sound(Sound::ToggleMute);
                return None;
            }
            p @ (Part::Back | Part::Play | Part::Next) => {
                cx.workers.sound(Sound::Player((p == Part::Next) as i32 - (p == Part::Back) as i32));
                return None;
            }
            Part::Media | Part::Sound | Part::Display => return None,
            Part::Bluetooth => "ms-settings:bluetooth",
            Part::Cast => "ms-settings-connectabledevices:devicediscovery",
            Part::Focus => "ms-settings:quiethours",
            Part::Calculator => "calculator:",
            Part::Timer => "ms-clock:",
            Part::Capture => "ms-screenclip:",
        };
        self.close(cx);
        apps::open(place);
        None
    }

    pub fn wheel(&mut self, cx: &Cx, by: i32) {
        if matches!(self.hot, Some(Part::Sound | Part::Mute)) {
            cx.workers.sound(Sound::Change(if by > 0 { 2 } else { -2 }));
        }
    }

    pub fn key(&mut self, cx: &Cx, key: u16) {
        if key == VK_ESCAPE.0 {
            self.close(cx);
        }
    }

    pub fn step(&mut self, dt: f32, cx: &Cx) -> bool {
        let mut busy = self.sheet.step(dt, cx);
        for (i, p) in SWITCHES.into_iter().enumerate() {
            self.lit[i].target = self.on(cx, p) as u8 as f32;
        }
        for s in self.lit.iter_mut().chain([&mut self.sound_level, &mut self.display_level]) {
            if cx.calm && !s.at_rest() {
                s.snap(s.target);
                self.sheet.dirty = true;
            }
            if s.step(dt) {
                busy = true;
                self.sheet.dirty = true;
            }
        }
        busy && self.sheet.surf.visible
    }

    pub fn paint(&mut self, cx: &mut Cx) {
        let parts = self.parts(cx);
        let (s, hot) = (self.status, self.hot);
        let media = self.media.clone();
        let sound = self.sound_level.value.clamp(0.0, 1.0);
        let display = self.display_level.value.clamp(0.0, 1.0);
        let lit = self.lit.map(|l| l.value.clamp(0.0, 1.0));
        self.sheet.paint(cx, None, |c, cx, strip, g| {
            let f = cx.scale;
            let ink = Color::WHITE;
            for (p, r) in &parts {
                if matches!(p, Part::Back | Part::Play | Part::Next | Part::Mute) {
                    continue;
                }
                let round = if *p == Part::Media { 26.0 * f } else { CELL * f / 2.0 };
                cx.plate(c, *r, round, strip, Material::Dim, 14.0 * f);
                let over = hot == Some(*p) && !matches!(p, Part::Media | Part::Sound | Part::Display);
                if over {
                    c.rrect(*r, round, ink.alpha(0.10));
                }
            }
            let mut words = |c: &mut Canvas, x: f32, mid: f32, room: f32, a: &str, b: &str| {
                let m = cx.text.get(a, 13.0 * f, true, room);
                if b.is_empty() {
                    return c.mask(&m, x, mid - m.h as f32 / 2.0, ink);
                }
                let n = cx.text.get(b, 11.0 * f, false, room);
                let top = mid - (m.h + n.h) as f32 / 2.0;
                c.mask(&m, x, top, ink);
                c.mask(&n, x, top + m.h as f32, ink.alpha(0.66));
            };
            for (p, r) in &parts {
                let o = (r.x + r.w / 2.0, r.y + r.h / 2.0);
                let near = (r.x + 33.0 * f, o.1);
                let k = SWITCHES.iter().position(|q| q == p).map_or(0.0, |i| lit[i]);
                if k > 0.0 {
                    c.rrect(*r, CELL * f / 2.0, Color::WHITE.alpha(k));
                }
                let tone = ink.mix(ACCENT, k);
                match p {
                    Part::Net => {
                        let on = s.net != Net::None;
                        c.circle(near, 18.5 * f, ink.alpha(if on { 1.0 } else { 0.22 }));
                        glyph::net(c, near, f * 1.15, s.net, if on { ACCENT } else { ink });
                        let (a, b) = match s.net {
                            Net::Wifi(_) => ("Wi-Fi", "Connected"),
                            Net::Cable => ("Ethernet", "Connected"),
                            Net::None => ("Wi-Fi", "Off"),
                        };
                        words(c, r.x + 60.0 * f, o.1, r.w - 70.0 * f, a, b);
                    }
                    Part::Focus => {
                        c.circle(near, 18.5 * f, ink.alpha(0.22));
                        glyph::moon(c, near, f, ink);
                        words(c, r.x + 60.0 * f, o.1, r.w - 70.0 * f, "Focus", "");
                    }
                    Part::Media => {
                        let art = Rect::new(r.x + 14.0 * f, r.y + 14.0 * f, 40.0 * f, 40.0 * f);
                        c.rrect(art, 9.0 * f, ink.alpha(0.18));
                        glyph::note(c, (art.x + 20.0 * f, art.y + 20.0 * f), f, ink.alpha(0.85));
                        let (a, b) = (media.title.as_str(), media.artist.as_str());
                        let a = if a.is_empty() { "Not Playing" } else { a };
                        words(c, r.x + 14.0 * f, r.y + 78.0 * f, r.w - 26.0 * f, a, b);
                    }
                    Part::Back | Part::Play | Part::Next => {
                        let turn = (*p == Part::Next) as i32 - (*p == Part::Back) as i32;
                        let a = if !media.there {
                            0.35
                        } else if hot == Some(*p) {
                            0.8
                        } else {
                            1.0
                        };
                        glyph::transport(c, o, f, turn, media.playing, ink.alpha(a));
                    }
                    Part::Sound | Part::Display => {
                        let (name, level) =
                            if *p == Part::Sound { ("Sound", sound) } else { ("Display", display) };
                        words(c, r.x + 18.0 * f, r.y + 20.0 * f, 200.0 * f, name, "");
                        let t = Panel::track(r, f);
                        c.rrect(t, t.h / 2.0, ink.alpha(0.28));
                        let quiet = *p == Part::Sound && s.muted;
                        let full = Rect { w: (t.w * level).max(t.h * (level > 0.0) as u8 as f32), ..t };
                        c.rrect(full, t.h / 2.0, ink.alpha(if quiet { 0.4 } else { 0.97 }));
                        let y = t.y + t.h / 2.0;
                        let (a, b) = ((r.x + 23.0 * f, y), (r.right() - 23.0 * f, y));
                        if *p == Part::Sound {
                            glyph::speaker(c, a, f * 0.95, 0, s.muted, ink);
                            glyph::speaker(c, b, f * 0.95, 3, false, ink);
                        } else {
                            glyph::sun(c, a, f, false, ink);
                            glyph::sun(c, b, f, true, ink);
                        }
                    }
                    Part::Mute => {}
                    Part::Bluetooth => glyph::bluetooth(c, o, f * 1.25, tone),
                    Part::Cast => glyph::cast(c, o, f * 1.2, tone),
                    Part::Dock => glyph::dock(c, o, f * 1.2, tone),
                    Part::Taskbar => glyph::taskbar(c, o, f * 1.2, tone),
                    Part::Dark => glyph::contrast(c, o, f * 1.35, tone),
                    Part::Calculator => glyph::calculator(c, o, f * 1.2, tone),
                    Part::Timer => glyph::timer(c, o, f * 1.3, tone),
                    Part::Capture => glyph::capture(c, o, f * 1.2, tone),
                }
            }
            if let Some(name) = hot.map(Part::name).filter(|n| !n.is_empty()) {
                let m = cx.text.get(name, 12.0 * f, false, g.w);
                let (w, h) = (m.w as f32 + 24.0 * f, 25.0 * f);
                let r = Rect::new(g.x + (g.w - w) / 2.0, g.bottom() - CAPTION * f + 3.0 * f, w, h);
                cx.plate(c, r, h / 2.0, strip, Material::Dim, 8.0 * f);
                c.mask(&m, r.x + 12.0 * f, r.y + (h - m.h as f32) / 2.0, ink);
            }
        });
    }
}
