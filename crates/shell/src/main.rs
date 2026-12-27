#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
mod app;
#[cfg(windows)]
mod apps;
#[cfg(windows)]
mod bar;
#[cfg(windows)]
mod calendar;
#[cfg(windows)]
mod cx;
#[cfg(windows)]
mod dock;
#[cfg(windows)]
mod finder;
#[cfg(windows)]
mod genie;
#[cfg(windows)]
mod glyph;
#[cfg(windows)]
mod grid;
mod group;
#[cfg(windows)]
mod live;
mod menu;
#[cfg(windows)]
mod mesh;
mod mission;
#[cfg(windows)]
mod panel;
#[cfg(windows)]
mod settings;
#[cfg(windows)]
mod sheet;
#[cfg(windows)]
mod speed;
mod stage;
#[cfg(windows)]
mod store;
#[cfg(windows)]
mod switcher;
mod taskbar;
#[cfg(windows)]
mod text;
#[cfg(windows)]
mod update;
#[cfg(windows)]
mod wifi;
#[cfg(windows)]
mod win;
#[cfg(windows)]
mod worker;

#[cfg(windows)]
fn main() {
    app::main();
}

#[cfg(not(windows))]
fn main() {
    eprintln!("Windows Flow runs on Windows. The crates `core` and `paint` build and test anywhere.");
}
