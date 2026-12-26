//! The menu bar: words and symbols straight on the wallpaper, with no bar behind them.

use crate::{
    calendar,
    cx::{Act, Cx, Material},
    glyph,
    live::{beats, What, ORANGE},
    menu::{At, List},
    taskbar::Edge,
    update,
    wifi::Found,
    win::{from_wide, Surface},
    worker::{Sound, Status},
};
use flow_core::motion::Spring;
use flow_paint::{logo, Color, Rect};
use windows::{
    core::{w, Result},
    Win32::{
        Foundation::{HWND, POINT, RECT},
        System::SystemInformation::GetLocalTime,
        UI::WindowsAndMessaging::{GetCursorPos, GetWindowRect, GetWindowTextW, IsIconic},
    },
};

pub const HEIGHT: f32 = 28.0;
/// Menu ids of the windows of the program in front.
pub const WINDOWS: usize = 300;
/// Menu ids of the networks around.
pub const NETWORKS: usize = 400;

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
    Live(What),
}

impl Part {
    fn has_menu(self) -> bool {
        matches!(self, Part::Logo | Part::App | Part::Window | Part::Battery | Part::Net)
    }
}

pub struct Bar {
    pub surf: Surface,
    pub edge: Edge,
    pub status: Status,
    pub app: String,
    pub login: bool,
    /// A newer version that waits for a restart.
    pub updated: Option<String>,
    /// None until the first look around.
    pub networks: Option<Found>,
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
    /// A maximised window has the screen; stay away until called.
    immersive: bool,
    shown: Spring,
    over: bool,
    /// Seconds since there was a reason to stay.
    away: f32,
    /// Live activities, from right to left, and what the timer says.
    pub live: Vec<What>,
    pub timer: Option<(String, bool)>,
    pub dirty: bool,
}

impl Bar {
    pub fn new() -> Result<Self> {
        let surf = Surface::new(w!("Windows Flow Menu Bar"), false)?;
        Ok(Self {
            edge: Edge::new(surf.hwnd, true),
            surf,
            status: Status::default(),
            app: String::new(),
            login: false,
            updated: None,
            networks: None,
            windows: Vec::new(),
            open: None,
            parts: Vec::new(),
            hot: None,
            glow: Spring::new(0.0, 0.16, 1.0),
            pos: (0, 0),
            covered: false,
            immersive: false,
            shown: Spring::new(1.0, 0.26, 1.0),
            over: false,
            away: 0.0,
            live: Vec::new(),
            timer: None,
            dirty: true,
        })
    }

    pub fn place(&mut self, cx: &Cx) {
        if !cx.cfg.menu_bar {
            self.edge.release();
            self.surf.show(false);
            return;
        }
        let high = (HEIGHT * cx.scale).round() as i32;
        let r = if self.immersive {
            self.edge.release();
            RECT { bottom: cx.screen.top + high, ..cx.screen }
        } else {
            self.edge.hold(cx.screen, high)
        };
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
        // A pointer that stands still where the bar came out sends no message.
        let near = self.immersive && !self.over && self.shown.target > 0.5 && {
            let mut p = POINT::default();
            let _ = unsafe { GetCursorPos(&mut p) };
            p.y < self.pos.1 + self.surf.h && (self.pos.0..self.pos.0 + self.surf.w).contains(&p.x)
        };
        // A timer that rings brings the bar out, and it stays.
        let rings = self.timer.as_ref().is_some_and(|t| t.1);
        let known = self.over || self.open.is_some() || rings;
        let stay = !self.immersive || known || near;
        self.away = if stay { 0.0 } else { self.away + dt };
        self.shown.target =
            if stay && (!self.immersive || self.shown.target > 0.5) || self.away < 0.35 { 1.0 } else { 0.0 };
        let waiting = self.immersive && !known && self.shown.target > 0.5;
        if cx.calm {
            self.glow.snap(self.glow.target);
            self.shown.snap(self.shown.target);
        }
        self.glow.step(dt) | self.shown.step(dt) | waiting
    }

    /// Come out although the pointer is not on the bar yet.
    pub fn call(&mut self) {
        self.away = 0.0;
        self.dirty = true;
    }

    pub fn set_immersive(&mut self, on: bool) {
        self.immersive = on;
        self.away = 1.0;
        self.dirty = true;
    }

    /// Is any of the bar on the screen?
    pub fn visible(&self) -> bool {
        self.shown.value > 0.02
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

        let timer = self.timer.as_ref().map(|t| cx.text.get(&t.0, size, true, 120.0 * f));
        let level = self.status.battery.filter(|_| cx.cfg.battery_percent);
        let percent = level.map(|b| cx.text.get(&format!("{b}%"), size, false, 80.0 * f));

        let mut parts = Vec::new();
        let slot = |x: f32, w: f32| Rect::new(x, 2.5 * f, w, h - 5.0 * f);
        let mut x = 10.0 * f;
        for (p, width) in [
            (Part::Logo, 36.0 * f),
            (Part::App, app.w as f32 + 20.0 * f),
            (Part::Window, window.w as f32 + 20.0 * f),
        ] {
            // The desktop has no window to minimise or move.
            let there =
                p == Part::Logo || !self.app.is_empty() && (p != Part::Window || !self.windows.is_empty());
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
            (Part::Battery, 44.0 * f + percent.as_ref().map_or(0.0, |p| p.w as f32 + 4.0 * f)),
        ] {
            if p != Part::Battery || self.status.battery.is_some() {
                x -= width;
                parts.push((p, slot(x, width)));
            }
        }
        for what in &self.live {
            let width = match what {
                What::Playing => 50.0 * f,
                What::Timer => 38.0 * f + timer.as_ref().map_or(0.0, |m| m.w as f32),
            };
            x -= width + 6.0 * f;
            parts.push((Part::Live(*what), slot(x, width)));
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
            if let Part::Live(what) = p {
                let rings = *what == What::Timer && self.timer.as_ref().is_some_and(|t| t.1);
                c.rrect(*r, r.h / 2.0, if rings { ORANGE } else { ink.alpha(0.15) });
            }
            c.rrect(*r, r.h / 2.0, ink.alpha(lit));
            let o = (r.x + r.w / 2.0, mid);
            match p {
                Part::Logo => {
                    let own = Rect::new(o.0 - 7.5 * f, o.1 - 7.5 * f, 15.0 * f, 15.0 * f);
                    if !cx.draw_mark(&mut c, own) {
                        logo(&mut c, o, 15.0 * f, ink);
                    }
                }
                Part::App => c.mask(&app, r.x + 10.0 * f, mid - app.h as f32 / 2.0, ink),
                Part::Window => c.mask(&window, r.x + 10.0 * f, mid - window.h as f32 / 2.0, ink),
                Part::Battery => {
                    if let Some(p) = &percent {
                        c.mask(p, r.x + 9.0 * f, mid - p.h as f32 / 2.0, ink);
                    }
                    let o = (r.right() - 22.0 * f, o.1);
                    glyph::battery(&mut c, o, f, s.battery.unwrap_or(0), s.charging, ink)
                }
                Part::Net => glyph::net(&mut c, o, f, s.net, ink),
                Part::Live(What::Playing) => {
                    glyph::note(&mut c, (r.x + 14.0 * f, mid), f * 0.66, ink);
                    beats(&mut c, (r.x + 32.0 * f, mid), f, true, ink);
                }
                Part::Live(What::Timer) => {
                    let rings = self.timer.as_ref().is_some_and(|t| t.1);
                    let tone = if rings { Color::rgb(0x1b1c20) } else { ink };
                    glyph::timer(&mut c, (r.x + 14.0 * f, mid), f * 0.72, if rings { tone } else { ORANGE });
                    if let Some(m) = &timer {
                        c.mask(m, r.x + 26.0 * f, mid - m.h as f32 / 2.0, tone);
                    }
                }
                Part::Search => glyph::lens(&mut c, o, f, ink),
                Part::Controls => glyph::switches(&mut c, o, f, ink),
                Part::Clock => c.mask(&clock, r.x + 9.0 * f, mid - clock.h as f32 / 2.0, ink),
            }
        }
        self.parts = parts;
        // It slides in from above the screen.
        let up = ((1.0 - self.shown.value.clamp(0.0, 1.0)) * h) as i32;
        self.surf.present(self.pos.0, self.pos.1 - up, 1.0);
        self.dirty = false;
    }

    fn at(&self, x: i32) -> Option<Part> {
        // The whole height counts, so the very edge of the screen works too.
        self.parts.iter().find(|(_, r)| (r.x..r.right()).contains(&(x as f32))).map(|p| p.0)
    }

    pub fn moved(&mut self, x: i32) {
        self.over = true;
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

    /// The live activity at `x`, and its middle on the screen.
    pub fn live_at(&self, x: i32) -> Option<(What, i32)> {
        let Some(Part::Live(what)) = self.at(x) else { return None };
        let (_, r) = self.parts.iter().find(|p| p.0 == Part::Live(what))?;
        Some((what, self.pos.0 + (r.x + r.w / 2.0) as i32))
    }

    /// With one menu open, the pointer opens the next one by passing over its title.
    pub fn slid_to(&self, x: i32) -> Option<Part> {
        let open = self.open.filter(|p| p.has_menu())?;
        self.at(x).filter(|p| p.has_menu() && *p != open)
    }

    pub fn left(&mut self) {
        self.over = false;
        self.glow.target = 0.0;
        self.dirty = true;
        if self.glow.at_rest() {
            self.hot = None;
        }
    }

    pub fn click(&mut self, x: i32) -> Option<Act> {
        match self.at(x)? {
            Part::Search => Some(Act::Search),
            Part::Controls => Some(Act::Controls),
            Part::Clock => Some(Act::Calendar),
            p => {
                self.open = Some(p);
                self.dirty = true;
                Some(Act::Menu)
            }
        }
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

    fn network_list(&self, l: List) -> List {
        let l = l.note("Wi-Fi");
        let l = match &self.networks {
            None => l.note("Looking for networks\u{2026}"),
            Some(Found::Nothing) => l.note("Wi-Fi is off or not there"),
            Some(Found::NeedsLocation) => l
                .note("Windows shows networks only with")
                .note("Location switched on")
                .act(Act::LocationSettings, "Location Settings\u{2026}"),
            Some(Found::Networks(all)) => {
                let mut l = l;
                for (i, n) in all.iter().enumerate() {
                    if i > 0 && all[i - 1].profile.is_some() && n.profile.is_none() {
                        l = l.line().note("Other Networks");
                    }
                    l = l.add(NETWORKS + i, &n.name, n.joined).signal(n.bars, n.locked);
                }
                l
            }
        };
        l.line()
            .act(Act::WifiFlyout, "Join with Password\u{2026}")
            .act(Act::WifiSettings, "Wi-Fi Settings\u{2026}")
    }

    /// The menu of the part that was clicked last.
    pub fn menu(&self, cx: &Cx) -> (List, At) {
        let part = self.open.unwrap_or(Part::Logo);
        let l = List::default();
        let list = match part {
            Part::Net => self.network_list(l),
            Part::App if self.windows.is_empty() => l
                .act(Act::Explorer, "New File Explorer Window")
                .act(Act::Downloads, "Open Downloads")
                .line()
                .act(Act::Wallpaper, "Change Wallpaper\u{2026}"),
            Part::App => l
                .act(Act::HideApp, &format!("Hide {}", self.app))
                .act(Act::HideOthers, "Hide Others")
                .line()
                .act(Act::QuitApp, &format!("Quit {}", self.app))
                .hint("Alt+F4"),
            Part::Window => {
                let mut l = l
                    .act(Act::Minimize, "Minimise")
                    .act(Act::Zoom, "Maximise")
                    .line()
                    .act(Act::MissionControl, "Mission Control")
                    .hint("Ctrl+Win+Up")
                    .act(Act::Expose, "Show All Windows of This App")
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
            _ => match &self.updated {
                Some(v) => l
                    .act(Act::About, "About Windows Flow")
                    .act(Act::FinishUpdate, &format!("Restart to Use {v}")),
                None if update::possible() => {
                    l.act(Act::About, "About Windows Flow").act(Act::CheckUpdate, "Check for Updates")
                }
                None => l.act(Act::About, "About Windows Flow"),
            }
            .line()
            .act(Act::Settings, "Windows Flow Settings\u{2026}")
            .act(Act::SystemSettings, "Windows Settings\u{2026}")
            .act(Act::Store, "Microsoft Store\u{2026}")
            .line()
            .act(Act::RecentItems, "Recent Items\u{2026}")
            .act(Act::ForceQuit, "Force Quit\u{2026}")
            .line()
            .act(Act::Sleep, "Sleep")
            .act(Act::Restart, "Restart\u{2026}")
            .act(Act::ShutDown, "Shut Down\u{2026}")
            .line()
            .act(Act::Lock, "Lock Screen")
            .hint("Win+L")
            .act(Act::LogOut, "Log Out\u{2026}")
            .line()
            .act(Act::Quit, "Quit Windows Flow"),
        };
        let x = self.parts.iter().find(|p| p.0 == part).map_or(0.0, |p| p.1.x);
        let y = self.pos.1 + self.surf.h + (2.0 * cx.scale) as i32;
        (list, At { x: self.pos.0 + x as i32, y, upward: false, centred: false })
    }
}

/// The date and time the way this person's Windows writes them.
fn clock(h24: bool) -> String {
    let now = unsafe { GetLocalTime() };
    format!("{}  {}", calendar::date(&now, w!("ddd d MMM")), calendar::time(&now, h24))
}
