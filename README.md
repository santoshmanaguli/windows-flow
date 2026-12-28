<p align="center"><img src="docs/icon.png" width="96" alt=""></p>
<h1 align="center">Windows Flow</h1>
<p align="center">A macOS-style dock, menu bar and search for Windows 10 and 11. Small, quick, open source.</p>

![Dock and menu bar on a real Windows desktop](docs/desktop.png)

Windows Flow is an independent project. It is not made, endorsed or sponsored by Microsoft or Apple.

> **State: 0.8, early.** Every change is tried on a real Windows desktop before it is released (Windows Server 2025, which
> shares its desktop with Windows 11). Reports from other computers are welcome.

## What it does

- **Dock.** Icons grow in a wave under the pointer, hop while a program starts or when it wants you, and have a dot while
  it runs. Click to open, show or minimise. Drag icons to put them in order, or up and away to remove them. Right click for
  windows, *Keep in Dock*, *Show All Windows*, *Hide* and *Quit*. Drag the thin line to change the size. Can hide by itself.
  Every program keeps its own icon, unchanged.
- **Windows flow.** A minimised window bends into its icon and comes out again, whichever way you open it. Maximising and
  going back is one movement too. All windows at once, with <kbd>Win</kbd>+<kbd>D</kbd> or three fingers on the touchpad, go
  and come together.
- **App switcher.** <kbd>Alt</kbd>+<kbd>Tab</kbd> shows the icons of the open programs in a row, as
  <kbd>⌘</kbd>+<kbd>Tab</kbd> does on a Mac. Keep <kbd>Alt</kbd> down: <kbd>Tab</kbd>, the arrows or the pointer choose, *Q*
  quits a program, *H* hides it, <kbd>Esc</kbd> changes nothing. <kbd>↑</kbd> <kbd>↓</kbd> go through its windows, and
  <kbd>Alt</kbd>+<kbd>`</kbd> to the next window of the same program. Two users of a browser are two entries with a number. *App switcher* in the settings gives Windows' own back. In front of a program that runs as administrator Windows'
  own one comes.
- **Mission Control.** <kbd>Ctrl</kbd>+<kbd>Win</kbd>+<kbd>↑</kbd> spreads all windows side by side, live. Click one to go to
  it.
- **Apps and Downloads.** The first icon of the dock shows all programs; type to narrow them down. The icon near the end
  shows the newest downloads.
- **Hot corners.** Push the pointer into a corner of the screen for Mission Control, the desktop, all apps, search, the lock
  screen or notifications. All are off until you choose.
- **Menu bar.** Words and symbols straight on the wallpaper, dark or light to suit it. The corner menu has recent items,
  *Force Quit*, sleep, restart and settings. Menus for the program in front: hide, quit, minimise, zoom, left and right
  half, all its windows. With one menu open, slide to the next.
- **Full screen.** A maximised window gets the whole screen, and so do windows side by side. Rest the pointer at the top or bottom edge, and the menu bar
  or the dock comes back. *Full screen when maximised* in the settings turns this off.
- **Wi-Fi menu and calendar** open under their symbols. Networks Windows already knows are joined with one click; for a
  new password Windows' own window opens. Windows 11 lists networks only while Location is switched on.
- **Control centre.** Separate pieces of glass for Wi-Fi, Bluetooth, casting, what is playing, focus, dock and taskbar,
  brightness, sound, dark mode, calculator, timer and screenshots.
- **Live activities**, as macOS has them since 27.3. What is playing, and a timer, are small ovals in the menu bar. Click
  one for more, right-click to hide it.
- **Liquid Glass slider**, from clear to tinted, as in macOS 27.
- **Search.** <kbd>Alt</kbd>+<kbd>Space</kbd> finds apps and files in Desktop, Documents and Downloads, works out sums
  (`15% * 2400`), starts timers (`timer 10 min`), and passes the rest to your browser. Round buttons narrow it to apps or files, or open the clipboard.

![Mission Control](docs/mission.png)
![All apps](docs/apps.png)
![Search](docs/search.png)
![Wi-Fi menu and calendar](docs/menus.png)

## Start

Download `windows-flow.exe` from the releases, or build it, and run it. No installation, no administrator rights.

It takes the place of the Windows taskbar and of Windows' own minimise animation; both come back when Windows Flow ends.
To keep the taskbar, for instance for the icons near its clock, switch off *Hide Windows taskbar* in the settings or in the
control centre. A small guard process brings it back if Windows Flow ends for any reason. If you ever need to
do that by hand:

```
windows-flow --restore
```

To remove Windows Flow: switch *Open at login* off, quit, then delete the file and `%APPDATA%\Windows Flow`.

## Not smooth, or no movement at all?

Windows has a switch for animations (*Settings, Accessibility, Visual effects*), and Windows Flow follows it. To have
movement here all the same, choose *Animations: On* under *Appearance* in the settings. The graphics card bends
the picture of a minimised window; where it cannot, the window
shrinks in one piece, which needs next to nothing.

`windows-flow --speed` shows every movement once and writes to `%APPDATA%\Windows Flow\speed.txt` how many pictures were
missed. Please put that file into a report about speed. `animations.txt` beside it has the last 40 real animations.

## Updates

Copies from the releases page look for a new version every three hours, check it, put it in place, and change to it when
you have been away for a minute and a half. Or choose *Check for Updates*
in the corner menu, which changes to it at once. The version before stays next to
the program as `windows-flow-previous.exe`; to go back, switch *Update automatically* off and swap the two names. Copies you build
yourself do not update.

The program is not signed, so Windows SmartScreen may warn. On a work computer, ask your IT department first.

## How it sits on Windows

Windows Flow is a layer on top. It draws its own dock, bar, menus and panels, and does not patch the Windows theme or any
system file. Title bars, Explorer and Settings keep the look Windows gives them. Windows Flow is light or dark as
Windows is, unless you choose otherwise. The icon in the corner is read from your own Windows, not included here.

## Settings

Click the Windows icon at the top left, then *Windows Flow Settings…*, or right-click the line in the dock. Changes take effect at once.

![Settings](docs/settings.png)

They are kept in `%APPDATA%\Windows Flow\config.txt`, which you may also edit by hand.

## Build

Install [Rust](https://rustup.rs) (and the Visual Studio C++ build tools when it asks), then:

```
cargo test --workspace
cargo build --release
```

The program is `target\release\windows-flow.exe`.

## Not there yet

- One screen only: the main one.
- With the taskbar hidden, the icons of the notification area are out of reach.
- Glass shows the wallpaper, blurred. It does not show windows behind it.
- The brightness slider appears only where the screen driver allows it: usually a laptop's own screen.
- Programs' own menus stay in their windows; Windows has no way to move them to the top.
- Dock on the left or right, Stage Manager, Quick Look and desktop widgets.

## Privacy

No telemetry, no account. Windows Flow itself uses the network for one thing: asking GitHub for a new version, which tells
GitHub your IP address as any visit does. *Update automatically* in the settings turns it off. Search reads file *names*, never
contents, and keeps them in memory. Choosing "Search the web" opens Google in your browser.

## Taking part

Reports, ideas and code are welcome. [CONTRIBUTING.md](CONTRIBUTING.md) has the few rules; people follow the
[code of conduct](CODE_OF_CONDUCT.md); weaknesses go to [SECURITY.md](SECURITY.md).

## Licence

[GPL-3.0-or-later](LICENSE): use it, change it, share it; versions you share must stay open source too.
All dependencies are open source (MIT or Apache-2.0). Text is set in
[Inter](https://github.com/rsms/inter), under the [SIL Open Font License](crates/shell/font/OFL.txt).

Inspired by [Smooth](https://github.com/fursonek/smooth), a more complete shell for Windows 11. Windows Flow shares no code
with it. Layout and proportions follow macOS 27; all symbols and the logo are drawn for Windows Flow, and no Apple
artwork or fonts are used. Not affiliated with Apple or Microsoft.
