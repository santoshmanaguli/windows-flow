//! What every part of the interface needs: scaling, colours, fonts, icons, settings.

use crate::{
    apps::Names,
    text::Text,
    worker::{Glass, Glasses, Workers, PICTURE},
};
use flow_core::config::{Config, Look, Motion, WAVE};
use flow_paint::{Backdrop, Canvas, Color, Image, Rect};
use std::{collections::HashMap, rc::Rc};
use windows::{
    core::{w, BOOL},
    Win32::{
        Foundation::{POINT, RECT},
        Graphics::Gdi::*,
        System::Registry::*,
        UI::{HiDpi::*, WindowsAndMessaging::*},
    },
};

/// Something chosen from a menu that concerns the whole program.
#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(usize)]
pub enum Act {
    Search = 1,
    /// Open the menu of the part of the bar that was clicked.
    Menu,
    Controls,
    About,
    SystemSettings,
    EditSettings,
    BatterySettings,
    AutoHide,
    Magnify,
    HideTaskbar,
    AutoUpdate,
    FinishUpdate,
    CheckUpdate,
    Settings,
    MenuBar,
    SearchFiles,
    /// All settings but the programs in the dock.
    Reset,
    Calendar,
    WifiMenu,
    WifiFlyout,
    WifiSettings,
    LocationSettings,
    Explorer,
    Downloads,
    Wallpaper,
    ChooseMark,
    WaveMark,
    WindowsMark,
    LookAuto,
    LookLight,
    LookDark,
    MotionAuto,
    MotionOn,
    MotionOff,
    LiveActivities,
    BatteryPercent,
    Corner0,
    Corner1,
    Corner2,
    Corner3,
    MissionControl,
    /// All windows of the program in front.
    Expose,
    Desktop,
    Apps,
    DownloadsGrid,
    Store,
    RecentItems,
    ForceQuit,
    LogOut,
    Notifications,
    FullScreen,
    Switcher,
    Genie,
    Larger,
    Smaller,
    Clock24,
    Login,
    Dark,
    Sleep,
    Restart,
    ShutDown,
    Lock,
    Quit,
    HideApp,
    HideOthers,
    QuitApp,
    Minimize,
    Zoom,
    LeftHalf,
    RightHalf,
}

impl Act {
    pub fn from_id(id: usize) -> Option<Act> {
        use Act::*;
        const ALL: [Act; 70] = [
            AutoUpdate,
            FinishUpdate,
            CheckUpdate,
            Settings,
            MenuBar,
            SearchFiles,
            Reset,
            Calendar,
            WifiMenu,
            WifiFlyout,
            WifiSettings,
            LocationSettings,
            Explorer,
            Downloads,
            Wallpaper,
            ChooseMark,
            WaveMark,
            WindowsMark,
            LookAuto,
            LookLight,
            LookDark,
            MotionAuto,
            MotionOn,
            MotionOff,
            LiveActivities,
            BatteryPercent,
            Corner0,
            Corner1,
            Corner2,
            Corner3,
            MissionControl,
            Expose,
            Desktop,
            Apps,
            DownloadsGrid,
            Store,
            RecentItems,
            ForceQuit,
            LogOut,
            Notifications,
            FullScreen,
            Switcher,
            Genie,
            Larger,
            Smaller,
            Search,
            Menu,
            Controls,
            About,
            SystemSettings,
            EditSettings,
            BatterySettings,
            AutoHide,
            Magnify,
            HideTaskbar,
            Clock24,
            Login,
            Dark,
            Sleep,
            Restart,
            ShutDown,
            Lock,
            Quit,
            HideApp,
            HideOthers,
            QuitApp,
            Minimize,
            Zoom,
            LeftHalf,
            RightHalf,
        ];
        ALL.into_iter().find(|a| *a as usize == id)
    }
}

/// Kinds of glass; see [`crate::worker::Glasses`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Material {
    Clear,
    Dim,
    Thick,
}

/// Space left around every icon, as a share of its cell.
pub const ICON_GAP: f32 = 0.055;

#[derive(Clone)]
enum Icon {
    Coming,
    Here(Rc<Image>),
    /// Neither the shell nor the file has one.
    Missing,
}

pub struct Cx {
    pub cfg: Config,
    pub scale: f32,
    pub screen: RECT,
    pub dark: bool,
    /// Show no animations.
    pub calm: bool,
    /// Windows is set to show none.
    pub windows_calm: bool,
    pub text: Text,
    pub glass: Box<Glasses>,
    pub names: Names,
    pub workers: Workers,
    icons: HashMap<String, Icon>,
    /// The size they were asked for, in real pixels.
    icon_px: i32,
}

impl Cx {
    pub fn new(cfg: Config, workers: Workers) -> Self {
        let mut cx = Self {
            cfg,
            scale: 1.0,
            screen: RECT::default(),
            dark: true,
            calm: false,
            windows_calm: false,
            text: Text::default(),
            glass: Box::new(Glasses {
                clear: Backdrop::plain(Color::rgb(0x34363c)),
                dim: Backdrop::plain(Color::rgb(0x24262c)),
                thick: Backdrop::plain(Color::rgb(0x24262c)),
                light_top: false,
            }),
            names: Names::default(),
            workers,
            icons: HashMap::new(),
            icon_px: 0,
        };
        cx.look();
        cx
    }

    /// Read the main screen, theme and animation setting again.
    pub fn look(&mut self) {
        let scale = self.scale;
        unsafe {
            let m = MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY);
            let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            if GetMonitorInfoW(m, &mut info).as_bool() {
                self.screen = info.rcMonitor;
            }
            let (mut dx, mut dy) = (96, 96);
            let _ = GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
            self.scale = dx as f32 / 96.0;
            let mut on = BOOL(1);
            let _ = SystemParametersInfoW(
                SPI_GETCLIENTAREAANIMATION,
                0,
                Some((&raw mut on).cast()),
                Default::default(),
            );
            self.windows_calm = !on.as_bool();
            self.calm = match self.cfg.motion {
                Motion::Auto => self.windows_calm,
                motion => motion == Motion::Off,
            };
            let (mut light, mut n) = (0u32, 4u32);
            let _ = RegGetValueW(
                HKEY_CURRENT_USER,
                w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"),
                w!("SystemUsesLightTheme"),
                RRF_RT_REG_DWORD,
                None,
                Some((&raw mut light).cast()),
                Some(&mut n),
            );
            self.dark = match self.cfg.look {
                Look::Auto => light == 0,
                look => look == Look::Dark,
            };
        }
        if self.scale != scale {
            self.text.reset();
            self.icons.clear();
        }
        self.workers.backdrop(Glass {
            w: self.width(),
            h: self.height(),
            dark: self.dark,
            tint: self.cfg.glass,
        });
    }

    pub fn width(&self) -> i32 {
        self.screen.right - self.screen.left
    }
    pub fn height(&self) -> i32 {
        self.screen.bottom - self.screen.top
    }
    /// Colour of text and symbols on glass.
    pub fn ink(&self) -> Color {
        if self.dark {
            Color::WHITE
        } else {
            Color::rgb(0x1b1c20)
        }
    }
    /// The wallpaper through `m` under a window at `pos`, for [`Cx::plate`].
    pub fn strip(&self, m: Material, pos: (i32, i32), w: i32, h: i32) -> Vec<u32> {
        let back = match m {
            Material::Clear => &self.glass.clear,
            Material::Dim => &self.glass.dim,
            Material::Thick => &self.glass.thick,
        };
        back.strip(pos.0 - self.screen.left, pos.1 - self.screen.top, w, h)
    }

    /// A piece of glass: a soft shadow and a thin edge that catches the light.
    pub fn plate(&self, c: &mut Canvas, r: Rect, round: f32, strip: &[u32], m: Material, shadow: f32) {
        let line = 1.0f32.max(0.9 * self.scale);
        let (cast, top, bottom) = match (m, self.dark) {
            (Material::Clear, _) => (0.16, 0.62, 0.40),
            (Material::Dim, _) => (0.20, 0.40, 0.22),
            (Material::Thick, true) => (0.42, 0.26, 0.12),
            (Material::Thick, false) => (0.24, 0.85, 0.55),
        };
        c.shadow(r, round, shadow, shadow * 0.3, Color::BLACK.alpha(cast));
        if m == Material::Thick {
            let edge = Color::BLACK.alpha(if self.dark { 0.45 } else { 0.12 });
            c.outline(r.grow(line), round + line, line, edge);
        }
        c.glass(r, round, strip);
        c.rim(r, round, line, Color::WHITE.alpha(top), Color::WHITE.alpha(bottom));
    }

    fn icon_px(&self) -> i32 {
        // The app switcher shows them larger than a small dock does.
        let most = (self.cfg.icon_size * self.cfg.magnify).max(104.0) * self.scale;
        (most.clamp(48.0, 256.0) as u32).next_power_of_two() as i32
    }

    /// The dock grew or shrank: get icons that are sharp at the new size. The old ones
    /// stay until the new ones are here.
    pub fn refit_icons(&mut self) {
        let px = self.icon_px();
        if std::mem::replace(&mut self.icon_px, px) != px {
            for target in self.icons.keys() {
                self.workers.icon(target, px);
            }
        }
    }

    /// The program's own icon as Windows has it. The first question sends for it.
    fn icon(&mut self, target: &str) -> Icon {
        if let Some(i) = self.icons.get(target) {
            return i.clone();
        }
        self.workers.icon(target, self.icon_px());
        self.icons.insert(target.to_string(), Icon::Coming);
        Icon::Coming
    }
    pub fn icon_ready(&mut self, target: String, img: Option<Image>) {
        self.icons.insert(target, img.map_or(Icon::Missing, |i| Icon::Here(Rc::new(i))));
    }
    pub fn keep_icons(&mut self, wanted: impl Fn(&str) -> bool) {
        self.icons.retain(|k, _| k.starts_with(PICTURE) || wanted(k));
    }

    /// Draw the person's own picture for the corner of the bar. Returns false if there is
    /// none, or it cannot be read.
    pub fn draw_mark(&mut self, c: &mut Canvas, r: Rect) -> bool {
        let what = match self.cfg.mark.as_deref() {
            // The icon this Windows gives to itself, read from the computer it runs on.
            None => format!("{PICTURE}{}", windows_file("@WLOGO_96x96.png")),
            Some(WAVE) => return false,
            Some(path) => format!("{PICTURE}{path}"),
        };
        match self.icon(&what) {
            Icon::Here(i) => c.image(&i, r, 1.0),
            Icon::Coming => {}
            Icon::Missing => return false,
        }
        true
    }

    /// Draw the icon of a program or file, unchanged. Only something that has none at all
    /// gets a tile with its first letter.
    pub fn draw_icon(&mut self, c: &mut Canvas, target: &str, name: &str, r: Rect, opacity: f32) {
        self.draw_icon_dim(c, target, name, r, opacity, 0.0);
    }

    /// Darkened by `dim`, as when it is pressed.
    pub fn draw_icon_dim(
        &mut self,
        c: &mut Canvas,
        target: &str,
        name: &str,
        r: Rect,
        opacity: f32,
        dim: f32,
    ) {
        let r = r.grow(-r.w * ICON_GAP);
        match self.icon(target) {
            Icon::Here(i) => return c.image_dim(&i, r, opacity, dim),
            Icon::Coming => return,
            Icon::Missing => {}
        }
        let hue = name.bytes().fold(7u32, |h, b| h.wrapping_mul(31).wrapping_add(b as u32));
        let tones = [0x5b7fd6, 0x4c9f8a, 0xc0785a, 0x9a6fc4, 0xb8577f, 0x6f8a4a];
        let tone = Color::rgb(tones[hue as usize % tones.len()]);
        let t = r;
        c.gradient(t, t.w * 0.27, tone.mix(Color::WHITE, 0.18).alpha(opacity), tone.alpha(opacity));
        let letter: String = name.chars().take(1).flat_map(char::to_uppercase).collect();
        let m = self.text.get(&letter, r.h * 0.5, true, r.w);
        let (x, y) = (r.x + (r.w - m.w as f32) / 2.0, r.y + (r.h - m.h as f32) / 2.0);
        c.mask(&m, x, y, Color::WHITE.alpha(opacity));
    }
}

/// A program that belongs to Windows.
pub fn windows_file(name: &str) -> String {
    let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    format!(r"{root}\System32\{name}")
}
