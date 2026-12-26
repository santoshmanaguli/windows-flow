//! Our files, all in %APPDATA%\Taranga.

use std::{fs, path::PathBuf};
use taranga_core::config::Config;

pub fn path(name: &str) -> Option<PathBuf> {
    let dir = PathBuf::from(std::env::var_os("APPDATA")?).join("Taranga");
    fs::create_dir_all(&dir).ok()?;
    Some(dir.join(name))
}

pub fn read(name: &str) -> Option<String> {
    let bytes = fs::read(path(name)?).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

/// Written beside the old file and swapped in, so a power cut never leaves half a file.
pub fn write(name: &str, text: &str) -> bool {
    let Some(p) = path(name) else { return false };
    let new = p.with_extension("new");
    fs::write(&new, text).is_ok() && fs::rename(&new, &p).is_ok()
}

pub fn remove(name: &str) {
    if let Some(p) = path(name) {
        let _ = fs::remove_file(p);
    }
}

pub fn exists(name: &str) -> bool {
    path(name).is_some_and(|p| p.exists())
}

pub const CONFIG: &str = "config.txt";

pub fn load_config() -> Config {
    read(CONFIG).map(|t| Config::parse(&t)).unwrap_or_default()
}

pub fn save_config(c: &Config) {
    write(CONFIG, &c.write());
}
