//! The menu bar: words and symbols straight on the wallpaper, with no bar behind them.

use crate::{
    apps,
    cx::{Act, Cx, Material},
    glyph,
    menu::{At, List},
    taskbar::Edge,
    win::{from_wide, Surface},
    worker::{Sound, Status},
};
use taranga_core::motion::Spring;
use taranga_paint::{logo, Color, Rect};
use windows::{
    core::{w, Result, PCWSTR},
    Win32::{
        Foundation::{HWND, RECT},
        Globalization::*,
        System::SystemInformation::GetLocalTime,
        UI::WindowsAndMessaging::{GetWindowRect, GetWindowTextW, IsIconic},
    },
};

pub const HEIGHT: f32 = 28.0;
/// Menu ids of the windows of the program in front.
pub const WINDOWS: usize = 300;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Part {
    Logo,
    App,
    Window,
    Battery,
    Net,
    Search,
    Controls,
    Clock,
}

impl Part {
    fn has_menu(self) -> bool {
        matches!(self, Part::Logo | Part::App | Part::Window | Part::Battery)
    }
}

pub struct Bar {
    pub surf: Surface,
    pub edge: Edge,
    pub status: Status,
    pub app: String,
    pub login: bool,
    /// Windows of the program in front.
    pub windows: Vec<HWND>,
    /// The part whose menu or panel is open.
    pub open: Option<Part>,
    parts: Vec<(Part, Rect)>,
    hot: Option<Part>,
    glow: Spring,
    pos: (i32, i32),
    /// A window reaches under the bar; then it needs glass to stay readable.
    covered: bool,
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
            windows: Vec::new(),
            open: None,
            parts: Vec::new(),
            hot: None,
            glow: Spring::new(0.0, 0.16, 1.0),
            pos: (0, 0),
            covered: false,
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
        self.surf.resize(r.right - r.left, r.bottom - r.top);
        self.pos = (r.left, r.top);
        self.dirty = true;
    }

    /// Look whether one of `windows` lies under the bar.
    pub fn check_cover(&mut self, windows: impl Iterator<Item = HWND>) {
        let (top, low) = (self.pos.1, self.pos.1 + self.surf.h);
        let (left, right) = (self.pos.0, self.pos.0 + self.surf.w);
        let under = |h: HWND| unsafe {
            let mut r = RECT::default();
            !IsIconic(h).as_bool()
                && GetWindowRect(h, &mut r).is_ok()
                && r.top < low - 2
                && r.bottom > top
                && r.left < right
                && r.right > left
        };
        let covered = windows.into_iter().any(under);
        if covered != self.covered {
            self.covered = covered;
            self.dirty = true;
        }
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
        let mid = h / 2.0;
        let light = if self.covered { !cx.dark } else { cx.glass.light_top };
        let ink = if light { Color::rgb(0x111114) } else { Color::WHITE };
        let size = 13.0 * f;
        let clock = cx.text.get(&clock(cx.cfg.clock_24h), size, false, 400.0 * f);
        let app = cx.text.get(&self.app, size, true, 420.0 * f);
        let window = cx.text.get("Window", size, false, 200.0 * f);

        let mut parts = Vec::new();
        let slot = |x: f32, w: f32| Rect::new(x, 2.5 * f, w, h - 5.0 * f);
        let mut x = 10.0 * f;
        for (p, width) in [
            (Part::Logo, 36.0 * f),
            (Part::App, app.w as f32 + 20.0 * f),
            (Part::Window, window.w as f32 + 20.0 * f),
        ] {
            let there = p == Part::Logo || !self.app.is_empty();
            if there {
                parts.push((p, slot(x, width)));
                x += width;
            }
        }
        let mut x = w - 8.0 * f;
        for (p, width) in [
            (Part::Clock, clock.w as f32 + 18.0 * f),
            (Part::Controls, 34.0 * f),
            (Part::Search, 34.0 * f),
            (Part::Net, 36.0 * f),
            (Part::Battery, 44.0 * f),
        ] {
            if p != Part::Battery || self.status.battery.is_some() {
                x -= width;
                parts.push((p, slot(x, width)));
            }
        }

        let s = self.status;
        let glow = self.glow.value.clamp(0.0, 1.0);
        let strip = self.covered.then(|| cx.strip(Material::Thick, self.pos, self.surf.w, self.surf.h));
        let mut c = self.surf.canvas();
        c.clear();
        // Invisible, but it makes the whole strip ours to click.
        c.rrect(Rect::new(0.0, 0.0, w, h), 0.0, Color::BLACK.alpha(0.005));
        if let Some(strip) = &strip {
            c.glass(Rect::new(0.0, 0.0, w, h), 0.0, strip);
        } else if !light {
            c.gradient(Rect::new(0.0, 0.0, w, h), 0.0, Color::BLACK.alpha(0.16), Color::BLACK.alpha(0.005));
        }
        for (p, r) in &parts {
            let lit = if self.open == Some(*p) {
                0.24
            } else if self.hot == Some(*p) {
                0.12 * glow
            } else {
                0.0
            };
            c.rrect(*r, r.h / 2.0, ink.alpha(lit));
            let o = (r.x + r.w / 2.0, mid);
            match p {
                Part::Logo => logo(&mut c, o, 15.0 * f, ink),
                Part::App => c.mask(&app, r.x + 10.0 * f, mid - app.h as f32 / 2.0, ink),
                Part::Window => c.mask(&window, r.x + 10.0 * f, mid - window.h as f32 / 2.0, ink),
                Part::Battery => glyph::battery(&mut c, o, f, s.battery.unwrap_or(0), s.charging, ink),
                Part::Net => glyph::net(&mut c, o, f, s.net, ink),
                Part::Search => glyph::lens(&mut c, o, f, ink),
                Part::Controls => glyph::switches(&mut c, o, f, ink),
                Part::Clock => c.mask(&clock, r.x + 9.0 * f, mid - clock.h as f32 / 2.0, ink),
            }
        }
        self.parts = parts;
        self.surf.present(self.pos.0, self.pos.1, 1.0);
        self.dirty = false;
    }

    fn at(&self, x: i32) -> Option<Part> {
        // The whole height counts, so the very edge of the screen works too.
        self.parts.iter().find(|(_, r)| (r.x..r.right()).contains(&(x as f32))).map(|p| p.0)
    }

    pub fn moved(&mut self, x: i32) {
        let now = self.at(x);
        if now != self.hot {
            self.dirty = true;
            if now.is_some() {
                self.hot = now;
                self.glow.snap(0.0);
            }
            self.glow.target = if now.is_some() { 1.0 } else { 0.0 };
        }
    }

    /// With one menu open, the pointer opens the next one by passing over its title.
    pub fn slid_to(&self, x: i32) -> Option<Part> {
        let open = self.open.filter(|p| p.has_menu())?;
        self.at(x).filter(|p| p.has_menu() && *p != open)
    }

    pub fn left(&mut self) {
        self.glow.target = 0.0;
        self.dirty = true;
        if self.glow.at_rest() {
            self.hot = None;
        }
    }

    pub fn click(&mut self, x: i32) -> Option<Act> {
        match self.at(x)? {
            Part::Search => return Some(Act::Search),
            Part::Controls => return Some(Act::Controls),
            Part::Net => apps::open("ms-availablenetworks:"),
            Part::Clock => apps::open("ms-actioncenter:"),
            p => {
                self.open = Some(p);
                self.dirty = true;
                return Some(Act::Menu);
            }
        }
        None
    }

    pub fn wheel(&mut self, cx: &Cx, by: i32) {
        if self.hot == Some(Part::Controls) {
            cx.workers.sound(Sound::Change(if by > 0 { 2 } else { -2 }));
        }
    }

    /// Where the control centre hangs: right edge of the screen, just below the bar.
    pub fn below(&self, cx: &Cx) -> i32 {
        self.pos.1 + self.surf.h + (6.0 * cx.scale) as i32
    }

    /// The menu of the part that was clicked last.
    pub fn menu(&self, cx: &Cx) -> (List, At) {
        let part = self.open.unwrap_or(Part::Logo);
        let l = List::default();
        let c = &cx.cfg;
        let list = match part {
            Part::App => l
                .act(Act::HideApp, &format!("Hide {}", self.app))
                .act(Act::HideOthers, "Hide Others")
                .line()
                .act(Act::QuitApp, &format!("Quit {}", self.app))
                .hint("Alt+F4"),
            Part::Window => {
                let mut l = l
                    .act(Act::Minimize, "Minimise")
                    .act(Act::Zoom, "Zoom")
                    .line()
                    .act(Act::LeftHalf, "Move to Left Half")
                    .hint("Win+Left")
                    .act(Act::RightHalf, "Move to Right Half")
                    .hint("Win+Right")
                    .line();
                for (i, h) in self.windows.iter().take(12).enumerate() {
                    let mut title = [0u16; 80];
                    let n = unsafe { GetWindowTextW(*h, &mut title) };
                    l = l.add(WINDOWS + i, &from_wide(&title[..n.max(0) as usize]), i == 0);
                }
                l
            }
            Part::Battery => {
                let how = if self.status.charging { "Power Adapter" } else { "Battery" };
                l.note(&format!("Battery  {}%", self.status.battery.unwrap_or(0)))
                    .note(&format!("Power Source: {how}"))
                    .line()
                    .act(Act::BatterySettings, "Battery Settings\u{2026}")
            }
            _ => l
                .act(Act::About, "About Taranga")
                .line()
                .act(Act::SystemSettings, "Windows Settings\u{2026}")
                .act(Act::EditSettings, "Taranga Settings File\u{2026}")
                .line()
                .tick(Act::AutoHide, "Hide Dock Automatically", c.auto_hide)
                .tick(Act::Magnify, "Dock Magnification", c.magnify > 1.0)
                .tick(Act::Plates, "Uniform Icons", c.icon_plates)
                .tick(Act::HideTaskbar, "Hide Windows Taskbar", c.hide_taskbar)
                .tick(Act::Clock24, "24-Hour Clock", c.clock_24h)
                .tick(Act::Login, "Open at Login", self.login)
                .line()
                .act(Act::Sleep, "Sleep")
                .act(Act::Restart, "Restart\u{2026}")
                .act(Act::ShutDown, "Shut Down\u{2026}")
                .line()
                .act(Act::Lock, "Lock Screen")
                .hint("Win+L")
                .line()
                .act(Act::Quit, "Quit Taranga"),
        };
        let x = self.parts.iter().find(|p| p.0 == part).map_or(0.0, |p| p.1.x);
        let y = self.pos.1 + self.surf.h + (2.0 * cx.scale) as i32;
        (list, At { x: self.pos.0 + x as i32, y, upward: false, centred: false })
    }
}

/// The date and time the way this person's Windows writes them.
fn clock(h24: bool) -> String {
    unsafe {
        let now = GetLocalTime();
        let mut buf = [0u16; 64];
        let day = w!("ddd d MMM");
        let n = GetDateFormatEx(
            PCWSTR::null(),
            ENUM_DATE_FORMATS_FLAGS(0),
            Some(&now),
            day,
            Some(&mut buf),
            None,
        );
        let date = from_wide(&buf[..n.max(0) as usize]);
        let how = if h24 { w!("HH:mm") } else { w!("h:mm tt") };
        let n = GetTimeFormatEx(PCWSTR::null(), TIME_FORMAT_FLAGS(0), Some(&now), how, Some(&mut buf));
        format!("{date}  {}", from_wide(&buf[..n.max(0) as usize]).to_uppercase())
    }
}
