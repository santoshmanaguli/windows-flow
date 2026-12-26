//! Settings: a small text file of `key = value` lines that people can edit.
//! Anything it does not understand is ignored, so a typo never stops the program.

/// Smallest and largest dock icons, in logical pixels.
pub const ICON_MIN: f32 = 24.0;
pub const ICON_MAX: f32 = 96.0;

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
    /// A picture for the top left corner instead of the wave.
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
            hide_taskbar: false,
            menu_bar: true,
            clock_24h: false,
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
                "hide_taskbar" => c.hide_taskbar = flag(c.hide_taskbar),
                "menu_bar" => c.menu_bar = flag(c.menu_bar),
                "clock_24h" => c.clock_24h = flag(c.clock_24h),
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
             \n# Windows taskbar: true hides it while Windows Flow runs\nhide_taskbar = {}\n\
             \n# Menu bar\nmenu_bar = {}\nclock_24h = {}\n# A picture for the top left corner; empty is the wave\nmark = {}\n\
             \n# Search file names in Desktop, Documents and Downloads\nsearch_files = {}\n\
             \n# Fetch new versions from GitHub\nauto_update = {}\n",
            self.icon_size,
            self.magnify,
            self.auto_hide,
            self.full_screen,
            self.genie,
            self.hide_taskbar,
            self.menu_bar,
            self.clock_24h,
            self.mark.as_deref().unwrap_or(""),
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
