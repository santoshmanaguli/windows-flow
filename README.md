<p align="center"><img src="docs/icon.png" width="96" alt=""></p>
<h1 align="center">Taranga</h1>
<p align="center">A macOS-style dock, menu bar and search for Windows 10 and 11. Small, quick, open source.</p>

![Dock, menu bar and a window](docs/desktop.png)

*Taraṅga* (तरङ्ग) is Sanskrit for *wave*: the shape the dock takes under the pointer.

> **State: 0.1, first version.** Developed and tested under Wine; reports from real Windows computers are welcome.
> The pictures here come from Wine, with sample battery, Wi-Fi and volume values.

## What it does

- **Dock.** Icons grow in a wave under the pointer, hop while a program starts, and show a dot while it runs. Click to
  open, show or minimise. Middle click for a new window. Right click to pin, move, close or pick a window. Can hide by itself.
- **Menu bar.** Program in front, volume (scroll to change, click to mute), network, battery, date and time.
- **Search.** <kbd>Alt</kbd>+<kbd>Space</kbd> finds apps, files in Desktop, Documents and Downloads, works out sums
  (`15% * 2400`), and passes the rest to your browser.
- Follows your wallpaper, dark or light mode, display scaling, and the Windows setting for no animations.

## Start

Download `taranga.exe` from the releases, or build it, and run it. No installation, no administrator rights.

It runs **beside** the Windows taskbar and changes nothing. To hide the taskbar, click the wave at the top left and choose
*Hide the Windows taskbar*. A small guard process brings it back if Taranga ends for any reason. If you ever need to
do that by hand:

```
taranga --restore
```

To remove Taranga: untick *Start with Windows* if you used it, quit, then delete the file and `%APPDATA%\Taranga`.

The program is not signed, so Windows SmartScreen may warn. On a work computer, ask your IT department first.

## Settings

Most are in the menu behind the wave. The rest are in `%APPDATA%\Taranga\config.txt`: icon size, magnification,
menu bar on or off, and the pinned apps.

## Build

Install [Rust](https://rustup.rs) (and the Visual Studio C++ build tools when it asks), then:

```
cargo test --workspace
cargo build --release
```

The program is `target\release\taranga.exe`.

## Not there yet

- One screen only: the main one.
- With the taskbar hidden, the icons of the notification area are out of reach.
- Glass shows the wallpaper, blurred. It does not show windows behind it.
- Programs' own menus stay in their windows; Windows has no way to move them to the top.
- Ideas for later: dragging icons, overview of all windows, app grid, control centre.

## Privacy

No telemetry, no account, no update check. Taranga itself never uses the network. Search reads file *names*, never
contents, and keeps them in memory. Choosing "Search the web" opens Google in your browser.

## Licence

[GPL-3.0-or-later](LICENSE): use it, change it, share it; versions you share must stay open source too.
All dependencies are open source (MIT or Apache-2.0).

Inspired by [Smooth](https://github.com/fursonek/smooth), a more complete shell for Windows 11. Taranga shares no code
with it. Not affiliated with Apple or Microsoft.
