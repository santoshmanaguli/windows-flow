//! What every part of the interface needs: scaling, colours, fonts, icons, settings.

use crate::{
    apps::Names,
    text::Text,
    worker::{Glass, Workers},
};
use std::{collections::HashMap, rc::Rc};
use taranga_core::config::Config;
use taranga_paint::{Backdrop, Canvas, Color, Image, Rect};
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
    AutoHide,
    Magnify,
    HideTaskbar,
    Clock24,
    Login,
    EditSettings,
    Lock,
    Sleep,
    Restart,
    ShutDown,
    Quit,
}

impl Act {
    pub const ALL: [Act; 12] = [
        Act::Search,
        Act::AutoHide,
        Act::Magnify,
        Act::HideTaskbar,
        Act::Clock24,
        Act::Login,
        Act::EditSettings,
        Act::Lock,
        Act::Sleep,
        Act::Restart,
        Act::ShutDown,
        Act::Quit,
    ];
    pub fn from_id(id: usize) -> Option<Act> {
        Act::ALL.into_iter().find(|a| *a as usize == id)
    }
}

pub struct Cx {
    pub cfg: Config,
    pub scale: f32,
    pub screen: RECT,
    pub dark: bool,
    /// Windows is set to show no animations.
    pub calm: bool,
    pub text: Text,
    pub back: Backdrop,
    pub names: Names,
    pub workers: Workers,
    icons: HashMap<String, Option<Rc<Image>>>,
}

impl Cx {
    pub fn new(cfg: Config, workers: Workers) -> Self {
        let mut cx = Self {
            cfg,
            scale: 1.0,
            screen: RECT::default(),
            dark: true,
            calm: false,
            text: Text::default(),
            back: Backdrop::plain(Color::rgb(0x24262c)),
            names: Names::default(),
            workers,
            icons: HashMap::new(),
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
            self.calm = !on.as_bool();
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
            self.dark = light == 0;
        }
        if self.scale != scale {
            self.text.reset();
            self.icons.clear();
        }
        self.workers.backdrop(Glass { w: self.width(), h: self.height(), dark: self.dark });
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
    /// The hairline that gives glass its edge.
    pub fn rim(&self) -> Color {
        if self.dark {
            Color::WHITE.alpha(0.16)
        } else {
            Color::WHITE.alpha(0.55)
        }
    }

    /// The icon if it is here; otherwise it is on its way.
    pub fn icon(&mut self, target: &str) -> Option<Rc<Image>> {
        if let Some(i) = self.icons.get(target) {
            return i.clone();
        }
        let most = self.cfg.icon_size * self.cfg.magnify * self.scale;
        let size = (most.clamp(48.0, 256.0) as u32).next_power_of_two() as i32;
        self.workers.icon(target, size);
        self.icons.insert(target.to_string(), None);
        None
    }
    pub fn icon_ready(&mut self, target: String, img: Option<Image>) {
        self.icons.insert(target, img.map(Rc::new));
    }
    pub fn keep_icons(&mut self, wanted: impl Fn(&str) -> bool) {
        self.icons.retain(|k, _| wanted(k));
    }

    /// An app icon, or a tile with its first letter while there is none.
    pub fn draw_icon(&mut self, c: &mut Canvas, target: &str, name: &str, r: Rect, opacity: f32) {
        if let Some(i) = self.icon(target) {
            return c.image(&i, r, opacity);
        }
        let hue = name.bytes().fold(7u32, |h, b| h.wrapping_mul(31).wrapping_add(b as u32));
        let tones = [0x5b7fd6, 0x4c9f8a, 0xc0785a, 0x9a6fc4, 0xb8577f, 0x6f8a4a];
        let tone = Color::rgb(tones[hue as usize % tones.len()]);
        let t = r.grow(-r.w * 0.06);
        c.gradient(t, t.w * 0.23, tone.mix(Color::WHITE, 0.18).alpha(opacity), tone.alpha(opacity));
        let letter: String = name.chars().take(1).flat_map(char::to_uppercase).collect();
        let m = self.text.get(&letter, r.h * 0.5, true, r.w);
        let (x, y) = (r.x + (r.w - m.w as f32) / 2.0, r.y + (r.h - m.h as f32) / 2.0);
        c.mask(&m, x, y, Color::WHITE.alpha(opacity));
    }
}
