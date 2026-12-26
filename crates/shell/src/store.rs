//! Our files, all in %APPDATA%\Windows Flow.

use flow_core::config::Config;
use std::{fs, path::PathBuf};

pub fn path(name: &str) -> Option<PathBuf> {
    let all = PathBuf::from(std::env::var_os("APPDATA")?);
    let dir = all.join("Windows Flow");
    if !dir.exists() {
        // The name until version 0.7. Settings move along.
        let _ = fs::rename(all.join("Taranga"), &dir);
    }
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

pub const CONFIG: &str = "config.txt";

pub fn load_config() -> Config {
    read(CONFIG).map(|t| Config::parse(&t)).unwrap_or_default()
}

pub fn save_config(c: &Config) {
    write(CONFIG, &c.write());
}
