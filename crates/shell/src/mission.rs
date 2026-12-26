//! Mission Control: all windows side by side, to choose one.

use crate::{
    apps,
    cx::{Cx, Material},
    stage::{frame, moved, Picture, Stage},
    win::{from_wide, Surface},
};
use flow_core::{
    motion::Spring,
    spread::{spread, Area},
};
use flow_paint::{Color, Rect};
use windows::{
    core::w,
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
};

struct Item {
    window: HWND,
    title: String,
    picture: Picture,
    /// Where it stands on the desktop, and where it goes to be chosen. Inside the stage.
    home: Area,
    spot: Area,
}

pub struct Mission {
    stage: Option<Stage>,
    /// Frame and title of the window under the pointer, above the pictures.
    marks: Option<Surface>,
    items: Vec<Item>,
    /// 0 is the desktop as it is, 1 is side by side.
    way: Spring,
    hot: Option<usize>,
    /// On the way back, and to which window.
    chosen: Option<HWND>,
    dirty: bool,
}

fn area(r: RECT) -> Area {
    [r.left as f32, r.top as f32, r.right as f32, r.bottom as f32]
}

impl Mission {
    pub fn new() -> Self {
        Self {
            stage: None,
            marks: None,
            items: Vec::new(),
            way: Spring::new(0.0, 0.34, 1.0),
            hot: None,
            chosen: None,
            dirty: false,
        }
    }

    pub fn is_open(&self) -> bool {
        self.stage.is_some() && self.way.target > 0.5
    }

    pub fn window(&self) -> Option<HWND> {
        self.stage.as_ref().map(|s| s.surf.hwnd)
    }

    /// Show all windows on the main screen, or only these.
    pub fn open(&mut self, cx: &Cx, ours: &[HWND], only: Option<&[HWND]>) {
        if self.stage.is_some() {
            return self.close(None);
        }
        let screen = cx.screen;
        let main = unsafe { MonitorFromRect(&screen, MONITOR_DEFAULTTOPRIMARY) };
        let on_main = |h: &HWND| unsafe { MonitorFromWindow(*h, MONITOR_DEFAULTTONEAREST) } == main;
        let windows: Vec<HWND> = apps::shown()
            .into_iter()
            .filter(on_main)
            .filter(|h| only.is_none_or(|o| o.contains(h)))
            .collect();
        let Some(mut stage) = Stage::wallpaper(screen, w!("Mission Control"), true) else { return };
        let f = cx.scale;
        let mut work = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        unsafe {
            let _ = GetMonitorInfoW(main, &mut work);
        }
        let room = area(moved(work.rcWork, -screen.left, -screen.top));
        let pad = 34.0 * f;
        let room = [room[0] + pad, room[1].max(32.0 * f) + pad, room[2] - pad, room[3] - pad];
        // From the back to the front, so that the front lies above.
        for h in windows.into_iter().rev() {
            let Some(picture) = Picture::new(stage.surf.hwnd, h) else { continue };
            let mut title = [0u16; 120];
            let n = unsafe { GetWindowTextW(h, &mut title) };
            let home = area(moved(frame(h), -screen.left, -screen.top));
            self.items.push(Item {
                window: h,
                title: from_wide(&title[..n.max(0) as usize]),
                picture,
                home,
                spot: home,
            });
        }
        let homes: Vec<Area> = self.items.iter().map(|i| i.home).collect();
        for (i, spot) in self.items.iter_mut().zip(spread(&homes, room, 30.0 * f)) {
            i.spot = spot;
        }
        self.way.snap(0.0);
        self.way.target = 1.0;
        self.chosen = None;
        self.hot = None;
        self.place();
        stage.show(ours);
        unsafe {
            let _ = SetForegroundWindow(stage.surf.hwnd);
            let _ = SetFocus(Some(stage.surf.hwnd));
        }
        if let Ok(marks) = Surface::new(w!("Mission Control Marks"), false) {
            unsafe {
                let style = GetWindowLongPtrW(marks.hwnd, GWL_EXSTYLE);
                SetWindowLongPtrW(marks.hwnd, GWL_EXSTYLE, style | WS_EX_TRANSPARENT.0 as isize);
            }
            self.marks = Some(marks);
        }
        self.stage = Some(stage);
        self.dirty = true;
    }

    /// Go back to the desktop, with `chosen` in front.
    pub fn close(&mut self, chosen: Option<HWND>) {
        if self.stage.is_none() || self.way.target < 0.5 {
            return;
        }
        self.way.target = 0.0;
        self.chosen = chosen;
        self.hot = None;
        self.dirty = true;
        if let Some(h) = chosen {
            // Now, behind the stage, while the click still gives us the right to.
            apps::focus(h);
            if let (Some(n), Some(stage)) = (self.items.iter().position(|i| i.window == h), &self.stage) {
                // Its picture has to come to the front as well, and the last one lies above.
                let mut item = self.items.remove(n);
                if let Some(p) = Picture::new(stage.surf.hwnd, h) {
                    item.picture = p;
                }
                self.items.push(item);
            }
        }
    }

    /// Another window took the keyboard, and not by our doing.
    pub fn blurred(&mut self) {
        if self.is_open() && self.way.value > 0.9 {
            self.close(None);
        }
    }

    fn place(&self) {
        let t = self.way.value;
        for i in &self.items {
            let at: [i32; 4] =
                std::array::from_fn(|k| (i.home[k] + (i.spot[k] - i.home[k]) * t).round() as i32);
            i.picture.put(RECT { left: at[0], top: at[1], right: at[2], bottom: at[3] }, None, 1.0);
        }
    }

    pub fn step(&mut self, dt: f32, cx: &mut Cx) -> bool {
        if self.stage.is_none() {
            return false;
        }
        if cx.calm {
            self.way.snap(self.way.target);
        }
        // On a slow computer rather a little longer than in leaps.
        let busy = self.way.step(dt.min(1.0 / 28.0));
        self.place();
        // The frame waits for the windows to be where it is.
        if self.dirty && (self.way.target < 0.5 || self.way.value > 0.96) {
            self.paint(cx);
        }
        if !busy && self.way.target < 0.5 {
            // The pictures lie exactly where the windows are.
            self.items.clear();
            self.marks = None;
            self.stage = None;
            return false;
        }
        busy
    }

    fn at(&self, x: i32, y: i32) -> Option<usize> {
        let (x, y) = (x as f32, y as f32);
        self.items.iter().rposition(|i| x >= i.spot[0] && x < i.spot[2] && y >= i.spot[1] && y < i.spot[3])
    }

    pub fn moved(&mut self, x: i32, y: i32) {
        let hot = self.at(x, y);
        if self.is_open() && hot != self.hot {
            self.hot = hot;
            self.dirty = true;
        }
    }

    pub fn click(&mut self, x: i32, y: i32) {
        let chosen = self.at(x, y).map(|i| self.items[i].window);
        self.close(chosen);
    }

    pub fn key(&mut self, key: u16) {
        let n = self.items.len();
        // As one reads: by rows, and from the left.
        let mut order: Vec<usize> = (0..n).collect();
        order.sort_by(|a, b| {
            let place = |i: usize| ((self.items[i].spot[1] / 90.0) as i32, self.items[i].spot[0] as i32);
            place(*a).cmp(&place(*b))
        });
        let now = self.hot.and_then(|h| order.iter().position(|i| *i == h));
        let next = match VIRTUAL_KEY(key) {
            VK_ESCAPE => return self.close(None),
            VK_RETURN | VK_SPACE => {
                let chosen = self.hot.map(|h| self.items[h].window);
                return self.close(chosen);
            }
            VK_RIGHT | VK_DOWN | VK_TAB if n > 0 => now.map_or(0, |i| (i + 1) % n),
            VK_LEFT | VK_UP if n > 0 => now.map_or(n - 1, |i| (i + n - 1) % n),
            _ => return,
        };
        self.hot = Some(order[next]);
        self.dirty = true;
    }

    fn paint(&mut self, cx: &mut Cx) {
        self.dirty = false;
        let hot = self.hot.filter(|_| self.way.target > 0.5).and_then(|i| self.items.get(i));
        let empty = self.items.is_empty() && self.way.target > 0.5;
        let Some(marks) = &mut self.marks else { return };
        let f = cx.scale;
        let (text, frame) = match hot {
            Some(i) => {
                let s = i.spot;
                let r = Rect::new(s[0], s[1], s[2] - s[0], s[3] - s[1]).grow(4.0 * f);
                (i.title.as_str(), Some(r))
            }
            None if empty => ("No windows are open", None),
            None => return marks.show(false),
        };
        // In pixels of the screen. The window is only as big as what it shows.
        let (w, h) = (cx.width() as f32, cx.height() as f32);
        let m = cx.text.get(text, 13.0 * f, true, 420.0 * f);
        let (bw, bh) = (m.w as f32 + 26.0 * f, 28.0 * f);
        let (x, y) = frame.map_or((w / 2.0, h / 2.0), |r| (r.x + r.w / 2.0, r.bottom() + 2.0 * f));
        let x = (x - bw / 2.0).clamp(8.0, (w - bw - 8.0).max(8.0));
        let label = Rect::new(x, y.min(h - bh - 8.0), bw, bh);
        let seen = frame.unwrap_or(label);
        let room = 24.0 * f;
        let (left, top) = (seen.x.min(label.x) - room, seen.y.min(label.y) - room);
        let (right, foot) =
            (seen.right().max(label.right()) + room, seen.bottom().max(label.bottom()) + room);
        let (left, top) = (left.floor(), top.floor());
        marks.resize((right - left).ceil() as i32, (foot - top).ceil() as i32);
        let at = (cx.screen.left + left as i32, cx.screen.top + top as i32);
        let strip = cx.strip(Material::Thick, at, marks.w, marks.h);
        let mut c = marks.canvas();
        c.clear();
        if let Some(r) = frame {
            let r = Rect { x: r.x - left, y: r.y - top, ..r };
            c.outline(r, 11.0 * f, 4.0 * f, Color::rgb(0x0a84ff));
        }
        let r = Rect { x: label.x - left, y: label.y - top, ..label };
        cx.plate(&mut c, r, bh / 2.0, &strip, Material::Thick, 10.0 * f);
        c.mask(&m, r.x + 13.0 * f, r.y + (bh - m.h as f32) / 2.0, cx.ink());
        marks.present(at.0, at.1, 1.0);
        marks.show(true);
    }
}
