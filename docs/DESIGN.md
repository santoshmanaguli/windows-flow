# Design

## Goal

The feel of the macOS dock, menu bar and Spotlight on ordinary Windows 10 and 11 laptops, without lag, without risk to
the desktop, and fully open source.

Not goals: copying Apple's icons or artwork, replacing Explorer, needing administrator rights.

## Rules

1. **Nothing happens, nothing runs.** The main loop sleeps in Windows until an event arrives. Frames are drawn only
   while something moves, paced by the compositor.
2. **Never lose the taskbar.** Before hiding it, write a note and start the guard. No guard, no hiding.
3. **The drawing thread never waits.** Icons, wallpaper, file lists, sound, network and starting programs are on other threads.
4. **The window procedure only takes notes.** It puts events in a queue; the loop acts on them. So no code runs in the
   middle of other code, even while a menu is open.

## Full screen

While a window is maximised on the main screen, the dock and the bar give up their edges and the taskbar is hidden with
the same note and guard as above. Nothing of ours lies at the borders then, so the corners of the window stay clickable.
Mouse messages (raw input, only registered during this time) tell when the pointer rests at a border.

Explorer shows a hidden taskbar again when the pointer touches the edge. So besides being hidden it is made fully
transparent and click-through; every way of giving it back undoes that first.

## Windows into icons

The compositor can show a live picture of a window, also a minimised one, inside a window of ours (`DwmRegisterThumbnail`).

On the main screen the graphics card bends the window (`mesh.rs`). A thread of its own holds a window outside the screen
with the live picture in it, has Windows hand that over as a texture (`Windows.Graphics.Capture`), and draws it as a mesh of
160 rows into a DirectComposition surface, one picture per refresh. The texture stays on the graphics card, is never read
back or stored, and capturing stops with the movement. Since Windows 11 24H2 a window marked as tool window or as never
active cannot be captured, so this one has neither mark. It has no title, which keeps it out of every switcher.

Nothing slow may happen during a movement: the main loop puts off housekeeping until it has ended, and questions to
Explorer, which can take a tenth of a second, are asked on a thread of their own (`Edge` in `taskbar.rs`).

Where this does not work, while the graphics card is still getting ready after a start, on other screens, and for a second
window at the same time, the window shrinks into the icon in one piece: a single live picture that the compositor scales.
Every computer manages that at every refresh.

Coming back and maximising are different: Windows shows the window at its new place first and tells us afterwards. So a
*stage* (`stage.rs`) is laid over the screen at once, a window of ours holding live pictures of everything as it was, and the
movement plays on it. When it ends the stage goes, and the real window is already there. The stage leaves out the taskbar.
Mission Control (`mission.rs`) is the same stage with every window on it.

Several windows at once (`group.rs`: Win+D, Win+M, three fingers on the touchpad) share one stage and shrink into their
icons together. The stage for their return, with the empty desktop, is made as soon as they are gone, because Windows puts
the windows back first and tells us afterwards.

With three fingers down Windows moves the windows itself, following the fingers, and minimises them when it is done. We
hear of that by Explorer's `AppThumbnailWindow` coming to the front, and show nothing: it would be the same thing twice.

The animation of Windows itself would run at the same time. It is switched off for the session with a note, and given
back by us or the guard.

## Updates

`update.rs` asks for the newest release of the repository that built this copy; the workflow bakes the address and the
version in. The file must match the SHA-256 GitHub names. A running program cannot be overwritten but can be renamed, so
the old one steps aside as `windows-flow-previous.exe`. The new copy is started with `--after <process>` and waits for the old
one to give back the taskbar and end. No version is installed twice, so a mislabelled release cannot cause a loop.

## The app switcher

`switcher.rs` takes Alt+Tab with a low-level keyboard hook on a thread that does nothing else, so that typing is never held
up. It only compares keys with the few it needs while Alt is down; nothing is kept. Windows does not show such a hook the
keys meant for programs that run as administrator, so there its own switcher appears.

Programs are told apart there by what a window calls itself for the taskbar (`PKEY_AppUserModel_ID`), so two users of a
browser are two entries. Chrome does not tell who they are, and we do not read its files, so they get numbers.

## Measured on a Mac

`tools/mac.sh` films a real Mac (macOS 27 on GitHub's `xcode-27` machine): push to the branch `try/mac` and the films arrive
in the branch `mac-results`. From there come the 0.48 s of the genie and its order (it leans over, the foot drops, the top
follows), the sizes of the app switcher, and that menus and the switcher are there and gone at once.

## What wakes us

Windows reports every step of the pointer as an object that moved. Hooked for all programs, that would wake the main loop
hundreds of times a second. So moves are only heard from the program in front, and the hook follows it.

Windows also slows down programs that are not in front. We ask for full speed, since a dock never is in front, and
advance movements by whole screen pictures, so that waking a little late does not show.

Which program a window belongs to is asked once and remembered; the question needs a process handle, or for Store apps
Explorer.

## Choices

**Rust, not assembly.** Rust compiles to machine code with no runtime or garbage collector. What people see as lag
comes from missed frames and waiting on slow calls, not from the last few percent of instruction speed.

**Our own painter, not Direct2D.** The dock is a small picture. Painting it on the processor takes a few milliseconds
at most (`cargo run --release -p flow-paint --example bench`), needs no graphics memory, works the same on every
driver, and can be tested anywhere. Windows still composites the result on the GPU. Large surfaces, such as
Mission Control, are live pictures the compositor scales.

**Springs in closed form.** Motion is the exact solution for the time that passed, so 60 Hz and 144 Hz look the same
and a slow frame causes no jump.

**Magnification as an integral.** The dock is one line stretched around the pointer by a continuous function. Icons
cannot overlap or shake, and the point under the pointer stays put.

**Glass that stays readable.** The wallpaper is blurred and tinted, then its brightness is limited where text stands on
it. The menu bar has no background; when a window lies under it, it gets one.

## Small laptops

Measured on a Mi NoteBook 14 (i5-10210U, Intel graphics of 2020, 125%), with `--speed`:

- A stage has no picture of its own (`WS_EX_NOREDIRECTIONBITMAP`). As an ordinary window as big as the screen it first sent
  8 MB of nothing to the graphics card; Mission Control missed 38 frames of 93, and now one or two of 119.
- A sheet that only fades is not painted again, just shown stronger or weaker.
- A stage is no bigger than the movement, and shows only windows that can be seen there.

## Inner windows of Chromium

Chrome, Edge, VS Code and others paint in a child window at their top left. When the space at the screen edge changes
while they are being maximised, that child can stay a menu bar's height too high, and they only ever resize it, never move
it. `apps::mend` looks at it whenever windows change, and puts it back.

## Measured from macOS 27

Taken from published screenshots, relative to the icon where that makes sense:

| | macOS | here |
|---|---|---|
| distance between icons | 1.31 icons | 1.30 |
| height of the dock | 1.63 icons | 1.63 |
| corner of the dock | about 0.35 of its height | 0.35 |
| running dot | 0.08 icons, 0.076 of the height above the foot | same |
| menu row, highlight | about 23 pt, round 8, `#007aff` | 24, 8, `#007aff` |
| control centre | four columns, gap 0.19 of a cell, no panel behind | gap 0.18 |

Three kinds of glass: *clear* (dock), *dim* (control centre, never too bright for white text) and *thick* (menus and
search, nearly opaque).

## Parts

| Where | What |
|---|---|
| `crates/core` | springs, dock layout, genie, sums, release feed, search ranking, settings file. No Windows, no `unsafe` |
| `crates/paint` | shapes, glass, shadows, pictures. No Windows, no `unsafe` |
| `crates/shell/app.rs` | start, main loop, wiring |
| `dock.rs`, `bar.rs`, `finder.rs` | the three things people see |
| `sheet.rs`, `menu.rs`, `panel.rs`, `calendar.rs` | glass that opens and closes, menus, control centre, calendar |
| `glyph.rs` | all symbols |
| `win.rs`, `text.rs` | see-through windows, event queue, text |
| `apps.rs` | open windows, starting and closing programs |
| `worker.rs` | everything slow |
| `settings.rs` | the settings window |
| `genie.rs` | windows flowing into icons |
| `mesh.rs` | the same on the graphics card |
| `group.rs` | several windows at once |
| `switcher.rs` | Alt+Tab |
| `stage.rs`, `mission.rs` | the screen redrawn with live pictures, all windows side by side |
| `grid.rs` | all apps, newest downloads |
| `live.rs` | live activities: what plays, timers |
| `speed.rs` | `--speed`: shows every movement and counts missed frames |
| `update.rs` | new versions |
| `wifi.rs` | networks around, joining known ones |
| `taskbar.rs` | hiding the taskbar, the guard, space at the screen edges |
| `tools/try.ps1`, `scenes.ps1` | uses Windows Flow on a real desktop, checks it, takes pictures |
