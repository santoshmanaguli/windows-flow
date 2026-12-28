//! The dock.

use crate::{
    apps::{self, Running},
    cx::{Act, Cx, Material, ICON_GAP},
    menu::{At, List},
    taskbar::Edge,
    win::{self, from_wide, Event, Surface},
};
use flow_core::{
    config::{ICON_MAX, ICON_MIN},
    dock::{self, Slot, Wave},
    motion::{hop, Spring},
};
use flow_paint::{Canvas, Color, Rect};
use windows::{
    core::{w, Result, PCWSTR},
    Win32::{
        Foundation::*,
        UI::{
            Input::KeyboardAndMouse::{ReleaseCapture, SetCapture},
            Shell::*,
            WindowsAndMessaging::*,
        },
    },
};

const HOP: f32 = 0.62;
/// Hop this long at most while waiting for a window.
const PATIENCE: f32 = 9.0;
/// Icons within this many slots of the pointer grow.
const REACH: f32 = 2.7;

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    /// Opens the grid of all apps.
    Apps,
    App,
    Line,
    Bin,
    Downloads,
}

/// A pinned icon under the pressed button.
struct Carry {
    target: String,
    from: (i32, i32),
    moving: bool,
}

struct Item {
    kind: Kind,
    key: String,
    target: String,
    name: String,
    pinned: bool,
    windows: Vec<HWND>,
    /// 0 is gone, 1 is there; the slot opens and closes with it.
    presence: Spring,
    /// Seconds since a start was asked for.
    waiting: Option<f32>,
}

impl Item {
    fn new(kind: Kind, target: String, cx: &mut Cx) -> Self {
        let (key, name) = match kind {
            Kind::App => (apps::resolve(&target).to_lowercase(), cx.names.get(&target)),
            Kind::Apps => ("apps".into(), "Apps".into()),
            Kind::Bin => ("bin".into(), "Recycle Bin".into()),
            Kind::Downloads => ("downloads".into(), "Downloads".into()),
            Kind::Line => ("line".into(), String::new()),
        };
        Self {
            kind,
            key,
            target,
            name,
            pinned: false,
            windows: Vec::new(),
            presence: Spring::new(0.0, 0.32, 0.85),
            waiting: None,
        }
    }
}

pub struct Dock {
    pub surf: Surface,
    pub edge: Edge,
    items: Vec<Item>,
    slots: Vec<Slot>,
    /// 1 while the pointer is on the dock.
    hover: Spring,
    shown: Spring,
    label: Spring,
    label_text: String,
    pointer: Option<f32>,
    active: Option<HWND>,
    /// Seconds the pointer has been away, for auto-hide.
    away: f32,
    strip: Vec<u32>,
    /// The glass at rest is light.
    light: bool,
    pos: (i32, i32),
    /// Icon size at rest, in real pixels.
    icon: f32,
    floor: i32,
    /// A maximised window has the screen; stay away until called.
    pub immersive: bool,
    /// Dragging the line: where the pointer was, and the icon size then.
    resizing: Option<(i32, f32)>,
    /// An icon that is held, and may be on its way to another place.
    carry: Option<Carry>,
    /// What the open menu is about.
    asked: Option<(String, Vec<HWND>, bool)>,
    /// A menu is open; stay as we are.
    pub held: bool,
    pub dirty: bool,
}

impl Dock {
    pub fn new() -> Result<Self> {
        let surf = Surface::new(w!("Windows Flow Dock"), false)?;
        Ok(Self {
            edge: Edge::new(surf.hwnd, false),
            surf,
            items: Vec::new(),
            slots: Vec::new(),
            hover: Spring::new(0.0, 0.22, 1.0),
            shown: Spring::new(1.0, 0.34, 0.92),
            label: Spring::new(0.0, 0.18, 1.0),
            label_text: String::new(),
            pointer: None,
            active: None,
            away: 0.0,
            strip: Vec::new(),
            light: false,
            pos: (0, 0),
            icon: 48.0,
            floor: 0,
            immersive: false,
            resizing: None,
            carry: None,
            asked: None,
            held: false,
            dirty: true,
        })
    }

    pub fn targets(&self) -> impl Iterator<Item = &str> {
        self.items.iter().map(|i| i.target.as_str())
    }

    fn pad(&self, cx: &Cx) -> f32 {
        // On macOS the glass is 1.63 times as high as the icons on it.
        let _ = cx;
        let drawn = self.icon * (1.0 - 2.0 * ICON_GAP);
        (drawn * 1.63 - self.icon) / 2.0
    }
    fn slot(&self) -> f32 {
        self.icon * 1.16
    }

    /// Bring the items in line with the pins and what is running.
    pub fn update(&mut self, cx: &mut Cx, running: Vec<Running>, active: Option<HWND>) {
        let first = self.items.is_empty();
        let mut old = std::mem::take(&mut self.items);
        let mut left: Vec<Running> = running;
        let mut take = |cx: &mut Cx, kind: Kind, target: &str, key: Option<&str>| -> Item {
            let at = old.iter().position(|i| match key {
                Some(k) => i.key == k,
                None => i.target == target,
            });
            match at {
                Some(i) => old.remove(i),
                None => Item::new(kind, target.to_string(), cx),
            }
        };

        let mut items: Vec<Item> = vec![take(cx, Kind::Apps, "", Some("apps"))];
        for pin in cx.cfg.pins.clone().unwrap_or_default() {
            let mut item = take(cx, Kind::App, &pin, None);
            // Two pins of one program: the first one gets the windows.
            if items.iter().any(|i| i.key == item.key && i.target == item.target) {
                continue;
            }
            item.pinned = true;
            item.windows = match left.iter().position(|r| r.key == item.key) {
                Some(i) => left.remove(i).windows,
                None => Vec::new(),
            };
            items.push(item);
        }
        // Programs keep the order in which they came, whichever is in front.
        let order: Vec<String> = old.iter().map(|i| i.key.clone()).collect();
        left.sort_by_key(|r| order.iter().position(|k| *k == r.key).unwrap_or(usize::MAX));
        let mut take = |cx: &mut Cx, kind: Kind, target: &str, key: &str| -> Item {
            match old.iter().position(|i| i.key == key) {
                Some(i) => old.remove(i),
                None => Item::new(kind, target.to_string(), cx),
            }
        };
        for r in left {
            let mut item = take(cx, Kind::App, &r.target, &r.key);
            item.pinned = false;
            item.windows = r.windows;
            items.push(item);
        }
        items.push(take(cx, Kind::Line, "", "line"));
        items.push(take(cx, Kind::Downloads, apps::DOWNLOADS, "downloads"));
        items.push(take(cx, Kind::Bin, apps::RECYCLE_BIN, "bin"));
        for i in &mut items {
            i.presence.target = 1.0;
            if first || cx.calm {
                i.presence.snap(1.0);
            }
        }
        // Whatever is left over closes its slot before it goes.
        for mut i in old {
            if !cx.calm && i.presence.value > 0.01 {
                i.presence.target = 0.0;
                i.windows.clear();
                i.waiting = None;
                let at = items.len().saturating_sub(3);
                items.insert(at, i);
            }
        }
        self.items = items;
        self.active = active;
        self.place(cx);
    }

    /// Work out sizes and where the window goes.
    pub fn place(&mut self, cx: &mut Cx) {
        let f = cx.scale;
        let extra = cx.cfg.magnify - 1.0;
        let room = cx.width() as f32 - 60.0 * f;
        self.icon = dock::fit(cx.cfg.icon_size * f, self.items.len(), room / 1.16, extra, REACH).floor();
        let slot = self.slot();
        let glass = self.icon + 2.0 * self.pad(cx);
        let margin = 6.0 * f;
        cx.refit_icons();

        self.floor = if self.resizing.is_some() {
            // Other windows make room once, at the end.
            self.floor
        } else if self.immersive {
            self.edge.release();
            cx.screen.bottom
        } else if cx.cfg.auto_hide {
            self.edge.release();
            let mut work = RECT::default();
            unsafe {
                let _ = SystemParametersInfoW(
                    SPI_GETWORKAREA,
                    0,
                    Some((&raw mut work).cast()),
                    Default::default(),
                );
            }
            if work.bottom > cx.screen.top {
                work.bottom.min(cx.screen.bottom)
            } else {
                cx.screen.bottom
            }
        } else {
            self.edge.hold(cx.screen, (glass + 2.0 * margin) as i32).bottom
        };

        let widths: f32 = self.items.iter().map(|i| self.width(i, slot, f)).fold(0.0, |a, b| a + b.max(0.0));
        let growth = extra * REACH * slot * 1.05;
        let w = (widths.max(self.items.len() as f32 * slot) + growth + 2.0 * self.pad(cx) + 70.0 * f) as i32;
        let w = w.min(cx.width());
        let h = (glass + margin + self.icon * (extra + 0.45) + 44.0 * f) as i32;
        // Widths settle on steps so that one more icon rarely means a new bitmap.
        let w = ((w + 127) / 128 * 128).min(cx.width());
        let pos = (cx.screen.left + (cx.width() - w) / 2, self.floor - h);
        if (w, h) != (self.surf.w, self.surf.h) || pos != self.pos {
            self.surf.resize(w, h);
            self.pos = pos;
            self.reglass(cx);
        }
        self.dirty = true;
    }

    pub fn reglass(&mut self, cx: &Cx) {
        self.strip = cx.strip(Material::Clear, self.pos, self.surf.w, self.surf.h);
        // The foot of the window is where the glass is.
        let low = &self.strip[self.strip.len() / 3 * 2..];
        let sum: f32 = low.iter().step_by(97).map(|p| Color::rgb(p & 0xff_ffff).luma()).sum();
        self.light = sum / low.len().div_ceil(97).max(1) as f32 > 105.0;
        self.dirty = true;
    }

    fn width(&self, i: &Item, slot: f32, f: f32) -> f32 {
        let full = if i.kind == Kind::Line { 15.0 * f } else { slot };
        full * i.presence.value.max(0.0)
    }

    fn layout(&mut self, cx: &Cx) {
        let slot = self.slot();
        let widths: Vec<f32> = self.items.iter().map(|i| self.width(i, slot, cx.scale)).collect();
        let wave = match self.pointer {
            Some(at) if cx.cfg.magnify > 1.0 && self.resizing.is_none() => {
                Wave { at, reach: REACH * slot, extra: (cx.cfg.magnify - 1.0) * self.hover.value.max(0.0) }
            }
            _ => Wave::FLAT,
        };
        self.slots = dock::layout(&widths, self.surf.w as f32 / 2.0, wave);
    }

    /// Move everything forward. Returns true while there is movement.
    pub fn step(&mut self, dt: f32, cx: &mut Cx) -> bool {
        let mut busy = false;
        self.layout(cx);
        self.name_it();
        let hovering = self.hover.target > 0.5;
        if cx.cfg.auto_hide || self.immersive {
            self.away = if hovering || self.resizing.is_some() { 0.0 } else { self.away + dt };
            let launching = self.items.iter().any(|i| i.waiting.is_some());
            // A pointer that stands still where the dock came out sends no message.
            let near = !hovering && self.shown.target > 0.5 && self.is_near(cx);
            if near {
                self.away = 0.0;
            }
            let stay = hovering || launching || self.away < 0.45;
            self.shown.target = if stay && (self.shown.target > 0.5 || hovering) { 1.0 } else { 0.0 };
            busy |= stay && !hovering && self.shown.target > 0.5;
        } else {
            self.shown.target = 1.0;
        }
        if cx.calm {
            for s in [&mut self.hover, &mut self.shown, &mut self.label] {
                if s.value != s.target {
                    s.snap(s.target);
                    self.dirty = true;
                }
            }
        }
        for s in [&mut self.hover, &mut self.shown, &mut self.label] {
            busy |= s.step(dt);
        }
        let mut closed = false;
        for i in &mut self.items {
            busy |= i.presence.step(dt);
            closed |= i.presence.target == 0.0 && i.presence.value <= 0.01;
            if let Some(t) = i.waiting {
                let next = t + dt;
                let landed = (t / HOP) as i32 != (next / HOP) as i32;
                let done = !i.windows.is_empty() || next > PATIENCE;
                i.waiting = if landed && done { None } else { Some(next) };
                // Waiting without hops needs no frames, only an end.
                busy = true;
            }
        }
        if closed {
            self.items.retain(|i| i.presence.target > 0.0 || i.presence.value > 0.01);
        }
        if self.hover.value <= 0.001 && !hovering {
            self.pointer = None;
        }
        busy
    }

    pub fn paint(&mut self, cx: &mut Cx) {
        self.layout(cx);
        let f = cx.scale;
        let (w, h) = (self.surf.w as f32, self.surf.h as f32);
        let pad = self.pad(cx);
        let glass_h = self.icon + 2.0 * pad;
        let margin = 6.0 * f;
        let hidden = 1.0 - self.shown.value;
        let down = hidden * (glass_h + margin * 2.0 + 4.0 * f);
        let left = self.slots.first().map_or(w / 2.0, |s| s.left);
        let right = self.slots.last().map_or(w / 2.0, |s| s.right);
        let glass = Rect::new(left - pad, h - margin - glass_h + down, right - left + 2.0 * pad, glass_h);
        let round = glass_h * 0.35;
        let base = glass.y + pad + self.icon;

        // Dots are black on light glass and white on dark, whatever the theme.
        let spot = if self.light { Color::rgb(0x101012) } else { Color::WHITE };
        let slot = self.slot();
        let out = self.is_out();
        let mut c = self.surf.canvas();
        c.clear();
        if hidden > 0.98 {
            // Nearly invisible, but enough for the pointer to find the dock.
            // Over a maximised window not even that: the border itself is watched then.
            if !self.immersive {
                c.rrect(Rect::new(glass.x, h - 3.0, glass.w, 3.0), 0.0, Color::BLACK.alpha(0.005));
            }
            self.surf.present(self.pos.0, self.pos.1, 1.0);
            self.dirty = false;
            return;
        }
        cx.plate(&mut c, glass, round, &self.strip, Material::Clear, 14.0 * f);
        // The very edge of the screen belongs to the icons above it.
        let foot = Rect::new(glass.x, glass.bottom(), glass.w, (h - glass.bottom()).max(0.0));
        c.rrect(foot, 0.0, Color::BLACK.alpha(0.005));

        let mut label = None;
        for (i, s) in self.items.iter().zip(&self.slots) {
            let show = i.presence.value.clamp(0.0, 1.0);
            if show < 0.02 {
                continue;
            }
            if i.kind == Kind::Line {
                let tall = glass_h * 0.74;
                let r =
                    Rect::new(s.center() - 0.5 * f, glass.y + (glass_h - tall) / 2.0, 1.0f32.max(f), tall);
                c.rrect(r, 0.0, spot.alpha(0.28 * show));
                continue;
            }
            let size = self.icon * s.width() / slot;
            let lift = i.waiting.filter(|_| !cx.calm).map_or(0.0, |t| hop(t, HOP) * self.icon * 0.42);
            let mut r = Rect::new(s.center() - size / 2.0, base - size - lift, size, size);
            let mut show = show;
            if self.carry.as_ref().is_some_and(|c| c.moving && i.pinned && c.target == i.target) {
                // In the hand: with the pointer, a little above the others.
                r.x = self.pointer.unwrap_or(s.center()) - size / 2.0;
                r.y -= 10.0 * f;
                show *= if out { 0.45 } else { 0.92 };
            }
            // Keep the pointer on the dock where a grown icon is see-through.
            c.rrect(Rect::new(s.left, r.y, s.width(), base - r.y), 0.0, Color::BLACK.alpha(0.005));
            if i.kind == Kind::Apps {
                apps_icon(&mut c, r.grow(-r.w * 0.06), show);
            } else {
                // Dark under the button and while its menu is open.
                let asked = self.held && self.asked.as_ref().is_some_and(|a| a.0 == i.target);
                let pressed = self.carry.as_ref().is_some_and(|c| !c.moving && c.target == i.target);
                let dim = if asked || pressed { 0.45 } else { 0.0 };
                cx.draw_icon_dim(&mut c, &i.target, &i.name, r, show, dim);
            }
            if !i.windows.is_empty() {
                let y = glass.bottom() - glass_h * 0.076;
                c.circle((s.center(), y), 1.9 * f, spot.alpha(0.88 * show));
            }
            if i.name == self.label_text && label.is_none() {
                label = Some((s.center(), r.y));
            }
        }
        if let (Some((x, y)), true) = (label, self.label.value > 0.01) {
            let k = self.label.value.clamp(0.0, 1.0);
            let m = cx.text.get(&self.label_text, 13.0 * f, false, 320.0 * f);
            let (bw, bh) = (m.w as f32 + 24.0 * f, 26.0 * f);
            let bx = (x - bw / 2.0).clamp(4.0, (w - bw - 4.0).max(4.0));
            let b = Rect::new(bx, (y - bh - 8.0 * f).max(1.0), bw, bh);
            let (fill, text) = if cx.dark {
                (Color::rgb(0x2c2d33), Color::WHITE)
            } else {
                (Color::rgb(0xf4f4f7), Color::rgb(0x1b1c20))
            };
            c.shadow(b, bh / 2.0, 9.0 * f, 2.0 * f, Color::BLACK.alpha(0.24 * k));
            c.rrect(b, bh / 2.0, fill.alpha(0.96 * k));
            c.outline(b, bh / 2.0, 1.0, Color::WHITE.alpha(if cx.dark { 0.16 } else { 0.7 } * k));
            c.mask(&m, b.x + 12.0 * f, b.y + (bh - m.h as f32) / 2.0, text.alpha(k));
        }
        self.surf.present(self.pos.0, self.pos.1, 1.0);
        self.dirty = false;
    }

    // ---- the pointer

    fn at(&self, x: i32) -> Option<usize> {
        dock::hit(&self.slots, x as f32).filter(|&i| self.items[i].presence.target > 0.0)
    }

    pub fn moved(&mut self, x: i32) {
        if self.held {
            return;
        }
        self.pointer = Some(x as f32);
        self.hover.target = 1.0;
        self.dirty = true;
        win::resize_cursor(self.resizing.is_some() || self.on_line(x));
    }

    /// Is the pointer on the dock, or between it and the foot of the screen?
    fn is_near(&self, cx: &Cx) -> bool {
        let p = pointer();
        let x = (p.x - self.pos.0) as f32;
        let ends = self.slots.first().zip(self.slots.last());
        let high = self.icon + 2.0 * self.pad(cx) + 6.0 * cx.scale;
        ends.is_some_and(|(a, b)| x >= a.left && x < b.right) && (p.y - self.floor).abs() <= high as i32
    }

    /// Where on the screen the icon of this window is, or goes when the dock comes out.
    pub fn icon_of(&self, cx: &Cx, h: HWND) -> Option<RECT> {
        let n = self.items.iter().position(|i| i.windows.contains(&h))?;
        let slot = self.slots.get(n)?;
        let size = self.icon as i32;
        let left = self.pos.0 + ((slot.left + slot.right) / 2.0) as i32 - size / 2;
        // An icon that stays hidden is below the edge of the screen.
        let away = cx.cfg.auto_hide && self.shown.value < 0.5;
        let top = if away { self.floor } else { self.floor - (6.0 * cx.scale + self.pad(cx)) as i32 - size };
        Some(RECT { left, top, right: left + size, bottom: top + size })
    }

    fn on_line(&self, x: i32) -> bool {
        self.at(x).is_some_and(|i| self.items[i].kind == Kind::Line)
    }

    /// Come out although the pointer is not on the dock yet.
    pub fn call(&mut self) {
        self.away = 0.0;
        self.shown.target = 1.0;
        self.dirty = true;
    }

    /// Go away or come back at once, for a window that takes or leaves the whole screen.
    pub fn set_immersive(&mut self, on: bool) {
        self.immersive = on;
        self.away = 1.0;
        self.dirty = true;
    }

    /// Pressing on the line and dragging changes the size, as on macOS.
    pub fn down(&mut self, cx: &Cx, x: i32) {
        if self.on_line(x) {
            self.resizing = Some((pointer().y, cx.cfg.icon_size));
            unsafe {
                SetCapture(self.surf.hwnd);
            }
        } else if let Some(i) = self.at(x).map(|i| &self.items[i]).filter(|i| i.pinned) {
            self.carry = Some(Carry { target: i.target.clone(), from: (x, pointer().y), moving: false });
            self.dirty = true;
            unsafe {
                SetCapture(self.surf.hwnd);
            }
        }
    }

    /// The held icon is so far above the dock that letting go takes it out.
    fn is_out(&self) -> bool {
        self.carry.as_ref().is_some_and(|c| c.moving) && pointer().y < self.floor - (self.icon * 2.4) as i32
    }

    /// Take the held icon along, and let the others make way.
    fn carry_on(&mut self, cx: &mut Cx, x: i32) -> bool {
        let slot = self.slot();
        let Some(c) = &mut self.carry else { return false };
        let far = (x - c.from.0).abs().max((pointer().y - c.from.1).abs());
        c.moving |= far as f32 > slot * 0.25;
        if !c.moving {
            return false;
        }
        let Some(from) = self.items.iter().position(|i| i.pinned && i.target == c.target) else {
            return false;
        };
        let to = if x < self.slots[from].left as i32 { from.checked_sub(1) } else { Some(from + 1) };
        if let Some(to) = to.filter(|t| self.items.get(*t).is_some_and(|i| i.pinned)) {
            let past = (x as f32 - self.slots[to].center()) * if to > from { 1.0 } else { -1.0 };
            let pins = cx.cfg.pins.get_or_insert_with(Vec::new);
            let place = |t: &str| pins.iter().position(|p| p == t);
            if let (true, Some(a), Some(b)) = (past > 0.0, place(&c.target), place(&self.items[to].target)) {
                pins.swap(a, b);
                self.items.swap(from, to);
            }
        }
        self.pointer = Some(x as f32);
        self.dirty = true;
        true
    }

    /// The program of this window wants to be seen. Its icon hops, unless it is in front.
    pub fn attention(&mut self, h: HWND) {
        let active = self.active;
        if let Some(i) = self.items.iter_mut().find(|i| i.windows.contains(&h) && active != Some(h)) {
            i.waiting.get_or_insert(0.0);
            self.dirty = true;
        }
    }

    /// The middle of the icon for apps or downloads, and the top of the dock, on the screen.
    pub fn spot(&self, cx: &Cx, apps: bool) -> (i32, i32) {
        let kind = if apps { Kind::Apps } else { Kind::Downloads };
        let n = self.items.iter().position(|i| i.kind == kind).unwrap_or(0);
        let x = self.slots.get(n).map_or(self.surf.w as f32 / 2.0, |s| s.center());
        let top = self.floor - (self.icon + 2.0 * self.pad(cx) + 18.0 * cx.scale) as i32;
        (self.pos.0 + x as i32, top)
    }

    /// Follow the pointer while the line is dragged. Returns false when it is not.
    pub fn drag(&mut self, cx: &mut Cx) -> bool {
        if self.carry.is_some() {
            let x = pointer().x - self.pos.0;
            return self.carry_on(cx, x);
        }
        let Some((from, size)) = self.resizing else { return false };
        let by = (from - pointer().y) as f32 / cx.scale;
        let size = (size + by).round().clamp(ICON_MIN, ICON_MAX);
        if size != cx.cfg.icon_size {
            cx.cfg.icon_size = size;
            self.place(cx);
        }
        true
    }

    /// The button was let go. Returns true if that ended a change of size.
    pub fn drop_line(&mut self, cx: &mut Cx) -> bool {
        let out = self.is_out();
        if let Some(c) = self.carry.take() {
            self.dirty = true;
            unsafe {
                let _ = ReleaseCapture();
            }
            if !c.moving {
                return false;
            }
            if out {
                cx.cfg.pins.get_or_insert_with(Vec::new).retain(|p| *p != c.target);
                win::push(Event::Timer(crate::app::REFRESH));
            }
            crate::store::save_config(&cx.cfg);
            self.left();
            self.dirty = true;
            return true;
        }
        if self.resizing.take().is_none() {
            return false;
        }
        unsafe {
            let _ = ReleaseCapture();
        }
        win::resize_cursor(false);
        crate::store::save_config(&cx.cfg);
        self.place(cx);
        // The dock has moved under the pointer.
        self.pointer = Some((pointer().x - self.pos.0) as f32);
        true
    }

    /// Name the icon under the pointer. Done for every frame, because icons slide under
    /// a pointer that stands still.
    fn name_it(&mut self) {
        let under = self
            .pointer
            .filter(|_| self.hover.target > 0.5 && self.resizing.is_none())
            .and_then(|x| self.at(x as i32));
        let under = under.map(|i| &self.items[i]).filter(|i| i.kind != Kind::Line);
        let carrying = self.carry.as_ref().is_some_and(|c| c.moving);
        self.label.target = (under.is_some() && !self.held && !carrying) as u8 as f32;
        if let Some(i) = under.filter(|i| i.name != self.label_text) {
            self.label_text = i.name.clone();
        }
    }

    pub fn left(&mut self) {
        if self.held || self.resizing.is_some() {
            return;
        }
        self.hover.target = 0.0;
        self.label.target = 0.0;
        self.dirty = true;
        win::resize_cursor(false);
    }

    pub fn click(&mut self, x: i32) {
        let Some(n) = self.at(x) else { return };
        let active = self.active;
        let i = &mut self.items[n];
        match (i.kind, i.windows.as_slice()) {
            (Kind::Line, _) => {}
            (Kind::Bin, _) => apps::open("shell:RecycleBinFolder"),
            (Kind::Apps, _) => win::push(Event::Act(Act::Apps)),
            (Kind::Downloads, _) => win::push(Event::Act(Act::DownloadsGrid)),
            (Kind::App, []) => {
                if i.waiting.is_none() {
                    i.waiting = Some(0.0);
                    apps::open(&i.target);
                }
            }
            (Kind::App, [one]) => {
                if active == Some(*one) {
                    win::push(Event::Shrink(*one))
                } else {
                    win::push(Event::Focus(*one))
                }
            }
            // Front window first in the list, so the last is the one not seen longest.
            (Kind::App, many) => {
                let front = active.is_some_and(|a| many.contains(&a));
                win::push(Event::Focus(if front { many[many.len() - 1] } else { many[0] }));
            }
        }
        self.dirty = true;
    }

    pub fn new_window(&mut self, x: i32) {
        let Some(i) = self.at(x) else { return };
        if self.items[i].kind == Kind::App {
            apps::open(&self.items[i].target);
        }
    }

    /// What a right click at `x` offers, and where.
    pub fn menu(&mut self, cx: &Cx, x: i32) -> (List, At) {
        let item = self.at(x).filter(|&i| self.items[i].kind != Kind::Line);
        let at = At {
            x: self.pos.0 + item.map_or(x as f32, |i| self.slots[i].center()) as i32,
            y: self.floor - (self.icon * cx.cfg.magnify + self.pad(cx) + 16.0 * cx.scale) as i32,
            upward: true,
            centred: true,
        };
        self.asked = None;
        self.label.target = 0.0;
        let Some(n) = item else {
            let c = &cx.cfg;
            let list = List::default()
                .add(Act::AutoHide as usize, "Hide Automatically", c.auto_hide)
                .add(Act::Magnify as usize, "Magnification", c.magnify > 1.0)
                .add(Act::FullScreen as usize, "Full Screen When Maximised", c.full_screen)
                .line()
                .add(Act::Larger as usize, "Make Dock Larger", false)
                .add(Act::Smaller as usize, "Make Dock Smaller", false)
                .line()
                .add(Act::HideTaskbar as usize, "Hide Windows Taskbar", c.hide_taskbar)
                .line()
                .add(Act::Settings as usize, "Windows Flow Settings\u{2026}", false)
                .add(Act::Quit as usize, "Quit Windows Flow", false);
            return (list, at);
        };
        let i = &self.items[n];
        if i.kind == Kind::Bin {
            let list = List::default().add(101, "Open", false).add(102, "Empty Recycle Bin", false);
            return (list, at);
        }
        if i.kind == Kind::Downloads {
            return (List::default().add(108, "Open in Explorer", false), at);
        }
        if i.kind == Kind::Apps {
            let list = List::default().add(Act::Apps as usize, "Show All Apps", false);
            return (list.add(Act::MissionControl as usize, "Mission Control", false), at);
        }
        let mut list = List::default();
        for (k, h) in i.windows.iter().take(12).enumerate() {
            let mut title = [0u16; 80];
            let len = unsafe { GetWindowTextW(*h, &mut title) };
            list = list.add(200 + k, &from_wide(&title[..len.max(0) as usize]), self.active == Some(*h));
        }
        list = list.line().add(103, if i.windows.is_empty() { "Open" } else { "New Window" }, false).add(
            104,
            "Keep in Dock",
            i.pinned,
        );
        if i.pinned && n > 1 {
            list = list.add(106, "Move Left", false);
        }
        if i.pinned && self.items.get(n + 1).is_some_and(|i| i.pinned) {
            list = list.add(107, "Move Right", false);
        }
        if i.target.contains(":\\") {
            list = list.add(111, "Show in Explorer", false);
        }
        if !i.windows.is_empty() {
            list = list.line().add(109, "Show All Windows", false).add(110, "Hide", false);
            list = list.add(105, "Quit", false);
        }
        self.asked = Some((i.target.clone(), i.windows.clone(), i.pinned));
        (list, at)
    }

    /// Carry out a choice from [`Dock::menu`].
    pub fn picked(&mut self, cx: &mut Cx, id: usize) {
        match id {
            101 => return apps::open("shell:RecycleBinFolder"),
            108 => return apps::open(apps::DOWNLOADS),
            // Windows asks for confirmation itself.
            102 => {
                std::thread::spawn(|| unsafe {
                    let _ = SHEmptyRecycleBinW(None, PCWSTR::null(), 0);
                });
                return;
            }
            _ => {}
        }
        let Some((target, windows, pinned)) = self.asked.take() else { return };
        let pins = cx.cfg.pins.get_or_insert_with(Vec::new);
        let at = pins.iter().position(|p| *p == target);
        match (id, at) {
            (103, _) => {
                if let Some(i) = self.items.iter_mut().find(|i| i.target == target) {
                    i.waiting = windows.is_empty().then_some(0.0);
                }
                apps::open(&target);
            }
            (104, Some(p)) if pinned => {
                pins.remove(p);
            }
            (104, _) => pins.push(target),
            (109, _) => windows.first().into_iter().for_each(|h| win::push(Event::Expose(*h))),
            (110, _) => windows.iter().for_each(|h| apps::minimize(*h)),
            (111, _) => apps::run("explorer.exe", &format!("/select,\"{target}\"")),
            (105, _) => windows.iter().for_each(|h| apps::close(*h)),
            (106, Some(p)) if p > 0 => pins.swap(p, p - 1),
            (107, Some(p)) if p + 1 < pins.len() => pins.swap(p, p + 1),
            (id @ 200..=211, _) => {
                windows.get(id - 200).into_iter().for_each(|h| win::push(Event::Focus(*h)))
            }
            _ => {}
        }
        if matches!(id, 104 | 106 | 107) {
            crate::store::save_config(&cx.cfg);
        }
    }
}

/// Where the pointer is on the screen. The dock changes size under it while the line is
/// dragged, so positions inside the window would jump.
fn pointer() -> POINT {
    let mut p = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut p);
    }
    p
}

/// The icon for all apps: nine coloured tiles on white glass.
fn apps_icon(c: &mut Canvas, r: Rect, show: f32) {
    let (top, foot) = (Color::rgb(0xffffff), Color::rgb(0xdfe3ea));
    c.gradient(r, r.w * 0.24, top.alpha(show), foot.alpha(show));
    let tones = [0xff5f57, 0xffa833, 0xffd23f, 0x34c759, 0x2bc4c9, 0x3a8dff, 0x6a5cff, 0xc05cf0, 0xff5fa2];
    let s = r.w * 0.19;
    for (i, tone) in tones.into_iter().enumerate() {
        let at = |n: usize| r.w * (0.27 + 0.23 * n as f32) - s / 2.0;
        let tile = Rect::new(r.x + at(i % 3), r.y + at(i / 3), s, s);
        c.rrect(tile, s * 0.3, Color::rgb(tone).alpha(show));
    }
}
