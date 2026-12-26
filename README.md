<p align="center"><img src="docs/icon.png" width="96" alt=""></p>
<h1 align="center">Taranga</h1>
<p align="center">A macOS-style dock, menu bar and search for Windows 10 and 11. Small, quick, open source.</p>

![Dock, menu bar and control centre](docs/desktop.png)

*Taraṅga* (तरङ्ग) is Sanskrit for *wave*: the shape the dock takes under the pointer.

> **State: 0.7, early.** Developed under Wine and tried on Windows 11; reports are welcome.
> The pictures here come from Wine, with sample values for battery, network, music, brightness and volume.

## What it does

- **Dock.** Icons grow in a wave under the pointer, hop while a program starts, and have a dot while it runs. Click to
  open, show or minimise. Middle click for a new window. Right click to pin, move or quit. Downloads and the Recycle Bin
  sit at the end. Can hide by itself. Drag the
  thin line up or down to make the dock larger or smaller. Every program keeps its own icon, unchanged.
- **Windows flow into the dock.** A minimised window bends into its icon and comes out again when you click it.
  *Minimise into dock icon* in the settings turns this off.
- **Menu bar.** Words and symbols straight on the wallpaper, dark or light to suit it. Menus for the program in front:
  hide, quit, minimise, zoom, left and right half, all its windows. With one menu open, slide to the next.
- **Full screen.** A maximised window gets the whole screen. Rest the pointer at the top or bottom edge, and the menu bar
  or the dock comes back. *Full Screen When Maximised* turns this off.
- **Wi-Fi menu and calendar** open under their symbols. Networks Windows already knows are joined with one click; for a
  new password Windows' own window opens. Windows 11 lists networks only while Location is switched on.
- **Control centre.** Separate pieces of glass for Wi-Fi, Bluetooth, casting, what is playing, focus, dock and taskbar,
  brightness, sound, dark mode, calculator, timer and screenshots.
- **Search.** <kbd>Alt</kbd>+<kbd>Space</kbd> finds apps and files in Desktop, Documents and Downloads, works out sums
  (`15% * 2400`), and passes the rest to your browser. Round buttons narrow it to apps or files, or open the clipboard.

![Search](docs/search.png)
![Wi-Fi menu and calendar](docs/menus.png)

## Start

Download `taranga.exe` from the releases, or build it, and run it. No installation, no administrator rights.

It runs **beside** the Windows taskbar. While it runs, Windows' own minimise animation is off; it comes back when
Taranga ends. To hide the taskbar, click the wave at the top left and choose
*Hide Windows taskbar* in the settings. A small guard process brings it back if Taranga ends for any reason. If you ever need to
do that by hand:

```
taranga --restore
```

To remove Taranga: switch *Open at login* off if you used it, quit, then delete the file and `%APPDATA%\Taranga`.

## Updates

Copies from the releases page look for a new version every three hours, check it, put it in place, and change to it when
you have been away for a minute and a half. Or choose *Check for Updates*
behind the wave, which changes to it at once. The version before stays next to
the program as `taranga-previous.exe`; to go back, switch *Update automatically* off and swap the two names. Copies you build
yourself do not update.

The program is not signed, so Windows SmartScreen may warn. On a work computer, ask your IT department first.

## How it sits on Windows

Taranga is a layer on top. It draws its own dock, bar, menus and panels, and does not patch the Windows theme or any
system file. Title bars, Explorer and Settings keep the look Windows gives them. The *Dark mode* switch is the one from
Windows Settings and affects all programs.

## Settings

Click the wave, then *Taranga Settings…*, or right-click the line in the dock. Changes take effect at once.

Most are in the menu behind the wave, also a picture of your own for that corner. The rest are in `%APPDATA%\Taranga\config.txt`: icon size, magnification,
minimise effect, updates, menu bar on or off, and the pinned apps.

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
- The brightness slider appears only where the screen driver allows it: usually a laptop's own screen.
- Programs' own menus stay in their windows; Windows has no way to move them to the top.
- Ideas for later: dragging icons, overview of all windows, app grid.

## Privacy

No telemetry, no account. Taranga itself uses the network for one thing: asking GitHub for a new version, which tells
GitHub your IP address as any visit does. *Update automatically* in the settings turns it off. Search reads file *names*, never
contents, and keeps them in memory. Choosing "Search the web" opens Google in your browser.

## Taking part

Reports, ideas and code are welcome. [CONTRIBUTING.md](CONTRIBUTING.md) has the few rules; people follow the
[code of conduct](CODE_OF_CONDUCT.md); weaknesses go to [SECURITY.md](SECURITY.md).

## Licence

[GPL-3.0-or-later](LICENSE): use it, change it, share it; versions you share must stay open source too.
All dependencies are open source (MIT or Apache-2.0). Text is set in
[Inter](https://github.com/rsms/inter), under the [SIL Open Font License](crates/shell/font/OFL.txt).

Inspired by [Smooth](https://github.com/fursonek/smooth), a more complete shell for Windows 11. Taranga shares no code
with it. Layout and proportions follow macOS 27; all symbols and the logo are drawn for Taranga, and no Apple
artwork or fonts are used. Not affiliated with Apple or Microsoft.
