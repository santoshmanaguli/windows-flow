//! The menu bar.

use crate::{
    apps,
    cx::{Act, Cx},
    menu::{At, List},
    taskbar::Edge,
    win::{from_wide, Surface},
    worker::{Net, Sound, Status},
};
use std::f32::consts::{FRAC_PI_2, PI};
use taranga_core::motion::Spring;
use taranga_paint::{logo, Canvas, Color, Rect};
use windows::{
    core::{w, Result, PCWSTR},
    Win32::{Foundation::RECT, Globalization::*, System::SystemInformation::GetLocalTime},
};

pub const HEIGHT: f32 = 28.0;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Part {
    Logo,
    Search,
    Volume,
    Net,
    Battery,
    Clock,
}

pub struct Bar {
    pub surf: Surface,
    pub edge: Edge,
    pub status: Status,
    pub app: String,
    pub login: bool,
    parts: Vec<(Part, Rect)>,
    hot: Option<Part>,
    glow: Spring,
    strip: Vec<u32>,
    pos: (i32, i32),
    pub dirty: bool,
}

impl Bar {
    pub fn new() -> Result<Self> {
        let surf = Surface::new(w!("Taranga Menu Bar"), false)?;
        Ok(Self {
            edge: Edge::new(surf.hwnd, true),
            surf,
            status: Status::default(),
            app: String::new(),
            login: false,
            parts: Vec::new(),
            hot: None,
            glow: Spring::new(0.0, 0.2, 1.0),
            strip: Vec::new(),
            pos: (0, 0),
            dirty: true,
        })
    }

    pub fn place(&mut self, cx: &Cx) {
        if !cx.cfg.menu_bar {
            self.edge.release();
            self.surf.show(false);
            return;
        }
        let r: RECT = self.edge.hold(cx.screen, (HEIGHT * cx.scale).round() as i32);
        let (w, h, pos) = (r.right - r.left, r.bottom - r.top, (r.left, r.top));
        if (w, h) != (self.surf.w, self.surf.h) || pos != self.pos || self.strip.is_empty() {
            self.surf.resize(w, h);
            self.pos = pos;
            self.reglass(cx);
        }
    }

    pub fn reglass(&mut self, cx: &Cx) {
        let (x, y) = (self.pos.0 - cx.screen.left, self.pos.1 - cx.screen.top);
        self.strip = cx.back.strip(x, y, self.surf.w, self.surf.h);
        self.dirty = true;
    }

    pub fn step(&mut self, dt: f32, cx: &Cx) -> bool {
        if cx.calm {
            self.glow.snap(self.glow.target);
        }
        self.glow.step(dt)
    }

    pub fn paint(&mut self, cx: &mut Cx) {
        let f = cx.scale;
        let (w, h) = (self.surf.w as f32, self.surf.h as f32);
        let ink = cx.ink();
        let mid = h / 2.0;
        let size = 13.0 * f;
        let clock = cx.text.get(&clock(cx.cfg.clock_24h), size, false, 400.0 * f);
        let app = cx.text.get(&self.app, size, true, 420.0 * f);

        // Right to left: what, how wide.
        let mut parts = Vec::new();
        let mut x = w - 6.0 * f;
        let mut add = |p: Part, width: f32| {
            x -= width;
            parts.push((p, Rect::new(x, 3.0 * f, width, h - 6.0 * f)));
        };
        add(Part::Clock, clock.w as f32 + 18.0 * f);
        let charge = self.status.battery.map(|b| cx.text.get(&format!("{b}%"), 12.0 * f, false, 99.0 * f));
        if let Some(m) = &charge {
            add(Part::Battery, m.w as f32 + 46.0 * f);
        }
        add(Part::Net, 32.0 * f);
        if self.status.volume.is_some() {
            add(Part::Volume, 34.0 * f);
        }
        add(Part::Search, 32.0 * f);
        parts.push((Part::Logo, Rect::new(8.0 * f, 3.0 * f, 36.0 * f, h - 6.0 * f)));

        let status = self.status;
        let (hot, glow) = (self.hot, self.glow.value.clamp(0.0, 1.0));
        let mut c = self.surf.canvas();
        c.clear();
        c.glass(Rect::new(0.0, 0.0, w, h), 0.0, &self.strip);
        c.gradient(Rect::new(0.0, 0.0, w, h), 0.0, Color::WHITE.alpha(0.05), Color::WHITE.alpha(0.0));
        c.rrect(Rect::new(0.0, h - 1.0, w, 1.0), 0.0, Color::BLACK.alpha(if cx.dark { 0.3 } else { 0.12 }));
        for (p, r) in &parts {
            if hot == Some(*p) {
                c.rrect(*r, 6.0 * f, ink.alpha(0.13 * glow));
            }
            let o = (r.x + r.w / 2.0, mid);
            match p {
                Part::Logo => logo(&mut c, o, 15.0 * f, ink),
                Part::Search => {
                    c.arc((o.0 - 1.4 * f, o.1 - 1.4 * f), 4.4 * f, 1.5 * f, 0.0, PI, ink);
                    c.line((o.0 + 2.1 * f, o.1 + 2.1 * f), (o.0 + 5.4 * f, o.1 + 5.4 * f), 1.7 * f, ink);
                }
                Part::Volume => speaker(&mut c, o, f, status.volume.unwrap_or(0), status.muted, ink),
                Part::Net => net(&mut c, o, f, status.net, ink),
                Part::Battery => {
                    if let (Some(m), Some(b)) = (&charge, status.battery) {
                        c.mask(m, r.x + 9.0 * f, mid - m.h as f32 / 2.0, ink);
                        battery(&mut c, (r.right() - 21.0 * f, mid), f, b, status.charging, ink);
                    }
                }
                Part::Clock => c.mask(&clock, r.x + 9.0 * f, mid - clock.h as f32 / 2.0, ink),
            }
        }
        c.mask(&app, 54.0 * f, mid - app.h as f32 / 2.0, ink);
        self.parts = parts;
        self.surf.present(self.pos.0, self.pos.1, 1.0);
        self.dirty = false;
    }

    fn at(&self, x: i32) -> Option<(Part, Rect)> {
        // The whole height counts, so the very edge of the screen works too.
        self.parts.iter().find(|(_, r)| (r.x..r.right()).contains(&(x as f32))).copied()
    }

    pub fn moved(&mut self, x: i32) {
        let now = self.at(x).map(|p| p.0);
        if now != self.hot {
            self.dirty = true;
            if now.is_some() {
                self.hot = now;
                self.glow.snap(0.0);
            }
            self.glow.target = if now.is_some() { 1.0 } else { 0.0 };
        }
    }

    pub fn left(&mut self) {
        self.glow.target = 0.0;
        self.dirty = true;
        if self.glow.at_rest() {
            self.hot = None;
        }
    }

    pub fn click(&mut self, x: i32) -> Option<Act> {
        match self.at(x)?.0 {
            Part::Logo => Some(Act::Menu),
            Part::Search => Some(Act::Search),
            Part::Volume | Part::Net | Part::Battery => Some(Act::Controls),
            Part::Clock => {
                apps::open("ms-actioncenter:");
                None
            }
        }
    }

    pub fn wheel(&mut self, cx: &Cx, by: i32) {
        if self.hot == Some(Part::Volume) {
            cx.workers.sound(Sound::Change(if by > 0 { 2 } else { -2 }));
        }
    }

    /// Just below the bar, at the left, where the menu opens.
    pub fn corner(&self, cx: &Cx) -> (i32, i32) {
        (self.pos.0 + (8.0 * cx.scale) as i32, self.pos.1 + self.surf.h + (6.0 * cx.scale) as i32)
    }

    pub fn menu(&self, cx: &Cx) -> (List, At) {
        let c = &cx.cfg;
        let list = List::default()
            .add(Act::Search as usize, "Search", false)
            .hint("Alt Space")
            .add(Act::Controls as usize, "Control centre", false)
            .line()
            .add(Act::AutoHide as usize, "Hide dock automatically", c.auto_hide)
            .add(Act::Magnify as usize, "Magnify icons", c.magnify > 1.0)
            .add(Act::Plates as usize, "Uniform icons", c.icon_plates)
            .add(Act::HideTaskbar as usize, "Hide the Windows taskbar", c.hide_taskbar)
            .add(Act::Clock24 as usize, "24-hour clock", c.clock_24h)
            .add(Act::Login as usize, "Start with Windows", self.login)
            .add(Act::EditSettings as usize, "Edit settings file", false)
            .line()
            .add(Act::Lock as usize, "Lock", false)
            .hint("Win L")
            .add(Act::Sleep as usize, "Sleep", false)
            .add(Act::Restart as usize, "Restart\u{2026}", false)
            .add(Act::ShutDown as usize, "Shut down\u{2026}", false)
            .line()
            .add(Act::Quit as usize, "Quit Taranga", false);
        let (x, y) = self.corner(cx);
        (list, At { x, y, upward: false, centred: false })
    }
}

/// The date and time the way this person's Windows writes them.
fn clock(h24: bool) -> String {
    unsafe {
        let now = GetLocalTime();
        let mut buf = [0u16; 64];
        let n = GetDateFormatEx(
            PCWSTR::null(),
            ENUM_DATE_FORMATS_FLAGS(0),
            Some(&now),
            w!("ddd d MMM"),
            Some(&mut buf),
            None,
        );
        let date = from_wide(&buf[..n.max(0) as usize]);
        let how = if h24 { w!("HH:mm") } else { w!("h:mm tt") };
        let n = GetTimeFormatEx(PCWSTR::null(), TIME_FORMAT_FLAGS(0), Some(&now), how, Some(&mut buf));
        format!("{date}  {}", from_wide(&buf[..n.max(0) as usize]))
    }
}

pub fn speaker(c: &mut Canvas, o: (f32, f32), f: f32, volume: u8, muted: bool, ink: Color) {
    let x = o.0 - 5.0 * f;
    c.rrect(Rect::new(x - 3.6 * f, o.1 - 2.1 * f, 3.6 * f, 4.2 * f), 0.8 * f, ink);
    let cone = [
        (x - 1.8 * f, o.1 - 1.6 * f),
        (x + 1.6 * f, o.1 - 4.4 * f),
        (x + 1.6 * f, o.1 + 4.4 * f),
        (x - 1.8 * f, o.1 + 1.6 * f),
    ];
    c.convex(&cone, 0.5 * f, ink);
    if muted || volume == 0 {
        let q = 2.3 * f;
        let m = (x + 7.0 * f, o.1);
        c.line((m.0 - q, m.1 - q), (m.0 + q, m.1 + q), 1.4 * f, ink);
        c.line((m.0 - q, m.1 + q), (m.0 + q, m.1 - q), 1.4 * f, ink);
        return;
    }
    for (i, at) in [1, 34, 67].into_iter().enumerate() {
        let a = if volume >= at { 1.0 } else { 0.28 };
        c.arc((x + 1.4 * f, o.1), (3.4 + 2.7 * i as f32) * f, 1.35 * f, 0.0, 0.72, ink.alpha(a));
    }
}

pub fn net(c: &mut Canvas, o: (f32, f32), f: f32, net: Net, ink: Color) {
    let foot = (o.0, o.1 + 4.6 * f);
    match net {
        Net::Cable => {
            c.outline(Rect::new(o.0 - 6.0 * f, o.1 - 5.0 * f, 12.0 * f, 8.0 * f), 1.8 * f, 1.4 * f, ink);
            c.line((o.0, o.1 + 3.0 * f), (o.0, o.1 + 5.0 * f), 1.4 * f, ink);
            c.line((o.0 - 3.2 * f, o.1 + 5.2 * f), (o.0 + 3.2 * f, o.1 + 5.2 * f), 1.4 * f, ink);
        }
        Net::Wifi(_) | Net::None => {
            let bars = if let Net::Wifi(b) = net { b } else { 0 };
            for (i, need) in [1, 2, 4].into_iter().enumerate() {
                let a = if bars >= need { 1.0 } else { 0.28 };
                if i == 0 {
                    c.circle(foot, 1.5 * f, ink.alpha(a));
                } else {
                    c.arc(foot, (1.0 + 3.9 * i as f32) * f, 1.7 * f, -FRAC_PI_2, 0.74, ink.alpha(a));
                }
            }
            if net == Net::None {
                c.line((o.0 - 5.0 * f, o.1 - 5.0 * f), (o.0 + 5.0 * f, o.1 + 5.0 * f), 1.4 * f, ink);
            }
        }
    }
}

pub fn battery(c: &mut Canvas, o: (f32, f32), f: f32, level: u8, charging: bool, ink: Color) {
    let r = Rect::new(o.0 - 11.5 * f, o.1 - 5.5 * f, 21.0 * f, 11.0 * f);
    c.outline(r, 3.2 * f, 1.2 * f, ink.alpha(0.5));
    c.rrect(Rect::new(r.right() + 1.0 * f, o.1 - 2.0 * f, 1.5 * f, 4.0 * f), 0.7 * f, ink.alpha(0.5));
    let inside = r.grow(-2.2 * f);
    let fill = if charging {
        Color::rgb(0x34c26a)
    } else if level <= 20 {
        Color::rgb(0xf0524a)
    } else {
        ink
    };
    let full = Rect { w: (inside.w * level as f32 / 100.0).max(2.0 * f), ..inside };
    c.rrect(full, 1.6 * f, fill);
    if charging {
        let m = (r.x + r.w / 2.0, o.1);
        let edge = [(1.0, -6.6), (-3.4, 0.9), (-0.4, 0.9), (-1.0, 6.6), (3.4, -0.9), (0.4, -0.9)];
        for (grow, col) in [(1.1, Color::BLACK.alpha(0.55)), (0.0, Color::WHITE)] {
            let p = |i: usize| (m.0 + edge[i].0 * f, m.1 + edge[i].1 * f);
            c.convex(&[p(0), p(5), p(2), p(1)], grow * f, col);
            c.convex(&[p(5), p(4), p(3), p(2)], grow * f, col);
        }
    }
}
