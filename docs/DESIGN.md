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

## Choices

**Rust, not assembly.** Rust compiles to machine code with no runtime or garbage collector. What people see as lag
comes from missed frames and waiting on slow calls, not from the last few percent of instruction speed.

**Our own painter, not Direct2D.** The dock is a small picture. Painting it on the processor takes a few milliseconds
at most (`cargo run --release -p taranga-paint --example bench`), needs no graphics memory, works the same on every
driver, and can be tested anywhere. Windows still composites the result on the GPU. If larger surfaces come (an
overview of all windows), those should use DirectComposition.

**Springs in closed form.** Motion is the exact solution for the time that passed, so 60 Hz and 144 Hz look the same
and a slow frame causes no jump.

**Magnification as an integral.** The dock is one line stretched around the pointer by a continuous function. Icons
cannot overlap or shake, and the point under the pointer stays put.

**Glass that stays readable.** The wallpaper is blurred and tinted, then its brightness is limited where text stands on
it. The menu bar has no background; when a window lies under it, it gets one.

## Measured from macOS 27

Taken from published screenshots, relative to the icon plate where that makes sense:

| | macOS | here |
|---|---|---|
| distance between icons | 1.31 plates | 1.30 |
| height of the dock | 1.63 plates | 1.63 |
| corner of the dock | about 0.35 of its height | 0.35 |
| running dot | 0.08 plates, 0.076 of the height above the foot | same |
| menu row, highlight | about 23 pt, round 8, `#007aff` | 24, 8, `#007aff` |
| control centre | four columns, gap 0.19 of a cell, no panel behind | gap 0.18 |

Three kinds of glass: *clear* (dock), *dim* (control centre, never too bright for white text) and *thick* (menus and
search, nearly opaque).

## Parts

| Where | What |
|---|---|
| `crates/core` | springs, dock layout, sums, search ranking, settings file. No Windows, no `unsafe` |
| `crates/paint` | shapes, glass, shadows, pictures. No Windows, no `unsafe` |
| `crates/shell/app.rs` | start, main loop, wiring |
| `dock.rs`, `bar.rs`, `finder.rs` | the three things people see |
| `sheet.rs`, `menu.rs`, `panel.rs` | glass that opens and closes, menus, control centre |
| `glyph.rs` | all symbols |
| `win.rs`, `text.rs` | see-through windows, event queue, text |
| `apps.rs` | open windows, starting and closing programs |
| `worker.rs` | everything slow |
| `taskbar.rs` | hiding the taskbar, the guard, space at the screen edges |
