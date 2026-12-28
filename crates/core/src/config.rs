//! Settings: a small text file of `key = value` lines that people can edit.
//! Anything it does not understand is ignored, so a typo never stops the program.

/// Smallest and largest dock icons, in logical pixels.
pub const ICON_MIN: f32 = 24.0;
pub const ICON_MAX: f32 = 96.0;

/// Light or dark, or whatever Windows is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Look {
    Auto,
    Light,
    Dark,
}

impl Look {
    const NAMES: [(Look, &str); 3] = [(Look::Auto, "auto"), (Look::Light, "light"), (Look::Dark, "dark")];
    pub fn name(self) -> &'static str {
        Self::NAMES.iter().find(|n| n.0 == self).map_or("auto", |n| n.1)
    }
}

/// Whether things move. Automatic is what Windows is set to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Motion {
    Auto,
    On,
    Off,
}

impl Motion {
    const NAMES: [(Motion, &str); 3] = [(Motion::Auto, "auto"), (Motion::On, "on"), (Motion::Off, "off")];
    pub fn name(self) -> &'static str {
        Self::NAMES.iter().find(|n| n.0 == self).map_or("auto", |n| n.1)
    }
}

/// What happens when the pointer is pushed into a corner of the screen.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Corner {
    #[default]
    Nothing,
    MissionControl,
    Desktop,
    Apps,
    Search,
    Notifications,
    Lock,
}

impl Corner {
    /// As in the settings file, and as people read it.
    pub const NAMES: [(Corner, &str, &str); 7] = [
        (Corner::Nothing, "nothing", "Off"),
        (Corner::MissionControl, "mission_control", "Mission Control"),
        (Corner::Desktop, "desktop", "Show Desktop"),
        (Corner::Apps, "apps", "Apps"),
        (Corner::Search, "search", "Search"),
        (Corner::Notifications, "notifications", "Notifications"),
        (Corner::Lock, "lock", "Lock Screen"),
    ];
    pub fn key(self) -> &'static str {
        Self::NAMES.iter().find(|n| n.0 == self).map_or("nothing", |n| n.1)
    }
    pub fn label(self) -> &'static str {
        Self::NAMES.iter().find(|n| n.0 == self).map_or("Off", |n| n.2)
    }
    /// The one after this, for a button that goes through all.
    pub fn next(self) -> Self {
        let i = Self::NAMES.iter().position(|n| n.0 == self).unwrap_or(0);
        Self::NAMES[(i + 1) % Self::NAMES.len()].0
    }
}

/// In `Config::mark`: the wave instead of the icon of Windows.
pub const WAVE: &str = "wave";

#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    /// Icon size at rest, in logical pixels.
    pub icon_size: f32,
    /// Size of the icon under the pointer compared to rest; 1.0 is off.
    pub magnify: f32,
    pub auto_hide: bool,
    /// A maximised window gets the whole screen; dock and bar come when the pointer
    /// touches their edge.
    pub full_screen: bool,
    /// Minimised windows flow into their icon.
    pub genie: bool,
    pub hide_taskbar: bool,
    pub menu_bar: bool,
    pub clock_24h: bool,
    pub battery_percent: bool,
    pub look: Look,
    /// Liquid Glass from 0, clear, to 1, tinted.
    pub glass: f32,
    pub motion: Motion,
    /// Alt+Tab shows programs, as on macOS.
    pub switcher: bool,
    /// Start with Windows.
    pub login: bool,
    /// Show in the menu bar what is playing.
    pub live: bool,
    /// Top left, top right, bottom left, bottom right.
    pub corners: [Corner; 4],
    /// Top left of the bar: nothing is the icon of this Windows, `WAVE`, or a picture.
    pub mark: Option<String>,
    pub search_files: bool,
    /// Fetch new versions and change to them while nobody is at the computer.
    pub auto_update: bool,
    /// None until the first run has filled the dock.
    pub pins: Option<Vec<String>>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            icon_size: 48.0,
            magnify: 1.7,
            auto_hide: false,
            full_screen: true,
            genie: true,
            hide_taskbar: true,
            menu_bar: true,
            clock_24h: false,
            battery_percent: false,
            look: Look::Auto,
            glass: 0.5,
            motion: Motion::Auto,
            switcher: true,
            login: true,
            live: true,
            corners: [Corner::Nothing; 4],
            mark: None,
            search_files: true,
            auto_update: true,
            pins: None,
        }
    }
}

impl Config {
    pub fn parse(text: &str) -> Self {
        let mut c = Self::default();
        for line in text.trim_start_matches('\u{feff}').lines() {
            let line = line.trim();
            if line.starts_with('#') {
                continue;
            }
            let Some((key, value)) = line.split_once('=') else { continue };
            let value = value.trim();
            let flag = |old| match value.to_ascii_lowercase().as_str() {
                "true" | "yes" | "on" | "1" => true,
                "false" | "no" | "off" | "0" => false,
                _ => old,
            };
            let number = |old: f32, lo: f32, hi: f32| match value.parse::<f32>() {
                Ok(v) if v.is_finite() => v.clamp(lo, hi),
                _ => old,
            };
            match key.trim() {
                "icon_size" => c.icon_size = number(c.icon_size, ICON_MIN, ICON_MAX),
                "magnify" => c.magnify = number(c.magnify, 1.0, 2.5),
                "auto_hide" => c.auto_hide = flag(c.auto_hide),
                "genie" => c.genie = flag(c.genie),
                "full_screen" => c.full_screen = flag(c.full_screen),
                // Until 0.8 this was `hide_taskbar`, which stood in every file as false whether
                // anyone had chosen that or not. So the old name counts for nothing.
                "keep_taskbar" => c.hide_taskbar = !flag(!c.hide_taskbar),
                "menu_bar" => c.menu_bar = flag(c.menu_bar),
                "clock_24h" => c.clock_24h = flag(c.clock_24h),
                "battery_percent" => c.battery_percent = flag(c.battery_percent),
                "look" => c.look = Look::NAMES.iter().find(|n| n.1 == value).map_or(c.look, |n| n.0),
                "glass" => c.glass = number(c.glass, 0.0, 1.0),
                "motion" => c.motion = Motion::NAMES.iter().find(|n| n.1 == value).map_or(c.motion, |n| n.0),
                "app_switcher" => c.switcher = flag(c.switcher),
                "open_at_login" => c.login = flag(c.login),
                "live_activities" => c.live = flag(c.live),
                k @ ("corner_top_left"
                | "corner_top_right"
                | "corner_bottom_left"
                | "corner_bottom_right") => {
                    let i = k.contains("bottom") as usize * 2 + k.contains("right") as usize;
                    c.corners[i] = Corner::NAMES.iter().find(|n| n.1 == value).map_or(c.corners[i], |n| n.0);
                }
                "mark" => c.mark = (!value.is_empty()).then(|| value.to_string()),
                "search_files" => c.search_files = flag(c.search_files),
                "auto_update" => c.auto_update = flag(c.auto_update),
                "pins_set" => {
                    c.pins.get_or_insert_with(Vec::new);
                }
                "pin" if !value.is_empty() => c.pins.get_or_insert_with(Vec::new).push(value.to_string()),
                _ => {}
            }
        }
        c
    }

    pub fn write(&self) -> String {
        let mut s = format!(
            "# Windows Flow settings. Save the file, then restart Windows Flow.\n\
             \n# Dock\nicon_size = {}\nmagnify = {}\nauto_hide = {}\n\
             \n# Maximised windows use the whole screen, dock and bar come at its edges\nfull_screen = {}\n\
             \n# Minimised windows flow into their icon in the dock\ngenie = {}\n\
             \n# Keep the Windows taskbar beside the dock\nkeep_taskbar = {}\n\
             \n# Menu bar\nmenu_bar = {}\nclock_24h = {}\nbattery_percent = {}\nlive_activities = {}\n# Top left: empty is the icon of Windows, or wave, or a picture\nmark = {}\n\
             \n# auto (as Windows), light or dark\nlook = {}\n\
             \n# Glass from 0 (clear) to 1 (tinted)\nglass = {}\n\
             \n# Animations: auto (as Windows), on or off\nmotion = {}\n\
             \n# Alt+Tab shows programs, as on macOS\napp_switcher = {}\n\
             \n# Start with Windows\nopen_at_login = {}\n\
             \n# Hot corners: nothing, mission_control, desktop, apps, search, notifications or lock\n\
             corner_top_left = {}\ncorner_top_right = {}\ncorner_bottom_left = {}\ncorner_bottom_right = {}\n\
             \n# Search file names in Desktop, Documents and Downloads\nsearch_files = {}\n\
             \n# Fetch new versions from GitHub\nauto_update = {}\n",
            self.icon_size,
            self.magnify,
            self.auto_hide,
            self.full_screen,
            self.genie,
            !self.hide_taskbar,
            self.menu_bar,
            self.clock_24h,
            self.battery_percent,
            self.live,
            self.mark.as_deref().unwrap_or(""),
            self.look.name(),
            self.glass,
            self.motion.name(),
            self.switcher,
            self.login,
            self.corners[0].key(),
            self.corners[1].key(),
            self.corners[2].key(),
            self.corners[3].key(),
            self.search_files,
            self.auto_update,
        );
        if let Some(pins) = &self.pins {
            s.push_str("\n# Pinned apps, left to right\npins_set = true\n");
            for p in pins {
                s.push_str(&format!("pin = {p}\n"));
            }
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn survives_a_round_trip() {
        let c = Config {
            icon_size: 40.0,
            auto_hide: true,
            glass: 0.25,
            motion: Motion::On,
            switcher: false,
            login: false,
            live: false,
            mark: Some(r"D:\pictures\om.png".into()),
            pins: Some(vec![r"C:\a=b\x.exe".into(), "shell:AppsFolder\\X!App".into()]),
            ..Config::default()
        };
        assert_eq!(Config::parse(&c.write()), c);
        let none = Config { pins: Some(vec![]), ..Config::default() };
        assert_eq!(Config::parse(&none.write()), none);
        assert_eq!(Config::parse(&Config::default().write()), Config::default());
    }

    #[test]
    fn nonsense_keeps_the_defaults() {
        let c = Config::parse("icon_size = NaN\nmagnify = big\nauto_hide = maybe\n???\n= =\nnew = 1");
        assert_eq!(c, Config::default());
        assert_eq!(Config::parse("icon_size = 9000").icon_size, 96.0);
    }

    #[test]
    fn settings_of_older_versions_still_load() {
        let c = Config::parse("icon_plates = true\nauto_hide = true\npin = C:\\a.exe");
        assert!(c.auto_hide && c.pins == Some(vec!["C:\\a.exe".into()]));
        assert!(!c.write().contains("icon_plates"));
    }

    #[test]
    fn notepad_files_work() {
        assert!(Config::parse("\u{feff}auto_hide = yes\r\nmagnify = 1\r\n").auto_hide);
    }
}
