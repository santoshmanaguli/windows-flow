//! Alt+Tab as Command+Tab is on macOS: a row of the open programs on glass, the last used
//! first. Tab and Shift+Tab or the arrows go through them, letting go of Alt chooses.
//!
//! Windows keeps Alt+Tab for itself, so a keyboard hook takes the key before it does. The
//! hook looks at nothing but the few keys below, on a thread that does nothing else, and
//! lets everything else through untouched.

use crate::{
    apps::Running,
    cx::{Cx, Material},
    sheet::Sheet,
    win::WM_SWITCH,
};
use flow_paint::Rect;
use std::{
    sync::atomic::{AtomicBool, AtomicIsize, Ordering::Relaxed},
    time::{Duration, Instant},
};
use windows::{
    core::{w, Result},
    Win32::{
        Foundation::*,
        UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
};

const ICON: f32 = 76.0;
const CELL: f32 = 98.0;
const PAD: f32 = 16.0;
const LABEL: f32 = 26.0;
/// Whoever is quicker than this knows where he goes, and needs no picture.
const WAIT: Duration = Duration::from_millis(110);

/// What a key means.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Key {
    Next = 1,
    Back,
    Choose,
    Cancel,
    Quit,
    Hide,
    /// The next window of the same program.
    Window,
}

impl Key {
    pub fn from(n: usize) -> Option<Self> {
        use Key::*;
        [Next, Back, Choose, Cancel, Quit, Hide, Window].into_iter().find(|k| *k as usize == n)
    }
}

static ON: AtomicBool = AtomicBool::new(false);
/// Between the first Tab and the end of Alt.
static GOING: AtomicBool = AtomicBool::new(false);
static TELL: AtomicIsize = AtomicIsize::new(0);

/// Take Alt+Tab, or leave it to Windows.
pub fn take(on: bool, tell: HWND) {
    TELL.store(tell.0 as isize, Relaxed);
    if ON.swap(on, Relaxed) == on || !on {
        return;
    }
    static STARTED: AtomicBool = AtomicBool::new(false);
    if STARTED.swap(true, Relaxed) {
        return;
    }
    std::thread::spawn(|| unsafe {
        let Ok(_hook) = SetWindowsHookExW(WH_KEYBOARD_LL, Some(key), None, 0) else {
            STARTED.store(false, Relaxed);
            return;
        };
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {}
    });
}

/// It ended in another way than by a key.
pub fn over() {
    GOING.store(false, Relaxed);
}

unsafe extern "system" fn key(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 && ON.load(Relaxed) {
        let k = &*(lp.0 as *const KBDLLHOOKSTRUCT);
        let down = matches!(wp.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
        if ours(VIRTUAL_KEY(k.vkCode as u16), down, k.flags.contains(LLKHF_ALTDOWN)) {
            return LRESULT(1);
        }
    }
    CallNextHookEx(None, code, wp, lp)
}

/// True keeps the key from everyone else.
unsafe fn ours(k: VIRTUAL_KEY, down: bool, alt: bool) -> bool {
    let held = |k: VIRTUAL_KEY| GetAsyncKeyState(k.0 as i32) < 0;
    let tell = |what: Key| {
        let to = HWND(TELL.load(Relaxed) as *mut _);
        let _ = PostMessageW(Some(to), WM_SWITCH, WPARAM(what as usize), LPARAM(0));
    };
    let going = GOING.load(Relaxed);
    if matches!(k, VK_MENU | VK_LMENU | VK_RMENU) {
        if going && !down {
            GOING.store(false, Relaxed);
            tell(Key::Choose);
        }
        return false;
    }
    let what = match k {
        // With Control the list of Windows stays open, and with Win it is another thing.
        VK_TAB if alt && !held(VK_CONTROL) && !held(VK_LWIN) => {
            Some(if held(VK_SHIFT) { Key::Back } else { Key::Next })
        }
        VK_OEM_3 if alt && !going && !held(VK_CONTROL) => Some(Key::Window),
        VK_RIGHT if going => Some(Key::Next),
        VK_LEFT if going => Some(Key::Back),
        VK_ESCAPE if going => Some(Key::Cancel),
        VK_Q if going => Some(Key::Quit),
        VK_H if going => Some(Key::Hide),
        _ => None,
    };
    let Some(what) = what else { return false };
    if down {
        if matches!(what, Key::Next | Key::Back) && !going {
            GOING.store(true, Relaxed);
        }
        if what == Key::Cancel {
            GOING.store(false, Relaxed);
        }
        // Alt alone, pressed and let go, opens the menu of a program. With a key in between,
        // one that means nothing, it does not.
        nothing();
        tell(what);
    }
    true
}

/// A key without a meaning. It also gives us the right to bring a window to the front, which
/// Windows grants to whom the last input came from.
pub fn nothing() {
    let key = |flags| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT { wVk: VIRTUAL_KEY(0xE8), dwFlags: flags, ..Default::default() },
        },
    };
    unsafe {
        SendInput(&[key(KEYBD_EVENT_FLAGS(0)), key(KEYEVENTF_KEYUP)], size_of::<INPUT>() as i32);
    }
}

fn pointer() -> (i32, i32) {
    let mut p = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut p);
    }
    (p.x, p.y)
}

/// Which of these programs comes right after the window `h`.
fn below(h: HWND, all: &[Running]) -> usize {
    let mut next = Some(h);
    for _ in 0..2000 {
        next = next.and_then(|h| unsafe { GetWindow(h, GW_HWNDNEXT) }.ok());
        let Some(n) = next else { break };
        if let Some(i) = all.iter().position(|r| r.windows.first() == Some(&n)) {
            return i;
        }
    }
    all.len()
}

pub struct Switcher {
    pub sheet: Sheet,
    pub all: Vec<Running>,
    names: Vec<String>,
    hot: usize,
    /// Going through them, perhaps not to be seen yet.
    since: Option<Instant>,
    /// The pointer lay here when it opened. It chooses only once it moves.
    pointer: (i32, i32),
}

impl Switcher {
    pub fn new() -> Result<Self> {
        Ok(Self {
            sheet: Sheet::quiet(w!("Windows Flow Switcher"), Material::Thick)?,
            all: Vec::new(),
            names: Vec::new(),
            hot: 0,
            since: None,
            pointer: (0, 0),
        })
    }

    pub fn going(&self) -> bool {
        self.since.is_some()
    }

    /// Begin with these, the one in front first.
    /// `own` is our settings window, if it is open.
    pub fn begin(&mut self, cx: &mut Cx, mut all: Vec<Running>, own: Option<HWND>) {
        self.names = all.iter().map(|r| cx.names.get(&r.target)).collect();
        if let Some(i) = own.and_then(|h| all.iter().position(|r| r.windows.contains(&h))) {
            self.names[i] = "Windows Flow Settings".into();
        } else if let Some(h) = own {
            let target = crate::update::home().to_string_lossy().into_owned();
            let at = below(h, &all);
            all.insert(at, Running { key: target.to_lowercase(), target, windows: vec![h] });
            self.names.insert(at, "Windows Flow Settings".into());
        }
        self.all = all;
        self.hot = 0;
        self.since = Some(Instant::now());
        self.pointer = pointer();
    }

    pub fn go(&mut self, by: isize) {
        let n = self.all.len() as isize;
        if n > 0 {
            self.hot = (self.hot as isize + by).rem_euclid(n) as usize;
            self.sheet.dirty = self.sheet.open;
        }
    }

    pub fn chosen(&self) -> Option<&Running> {
        self.all.get(self.hot)
    }

    /// Without the chosen one, which was quit.
    pub fn drop_chosen(&mut self, cx: &mut Cx) {
        if self.hot < self.all.len() {
            self.all.remove(self.hot);
            self.names.remove(self.hot);
            self.hot = self.hot.min(self.all.len().saturating_sub(1));
        }
        if self.sheet.open && !self.all.is_empty() {
            self.show(cx);
            self.sheet.settle();
        }
    }

    pub fn end(&mut self) {
        self.since = None;
        over();
        if self.sheet.open {
            self.sheet.close();
        }
    }

    /// Milliseconds until it should be seen.
    pub fn wait() -> u32 {
        WAIT.as_millis() as u32
    }

    pub fn show(&mut self, cx: &mut Cx) {
        let f = cx.scale;
        let n = self.all.len().max(1) as f32;
        let cell = self.cell_size(cx);
        let (w, h) = (n * cell + 2.0 * PAD * f, cell + (2.0 * PAD + LABEL) * f);
        // A name longer than the row still has to fit.
        let w = w.max(220.0 * f);
        let s = cx.screen;
        let (x, y) = ((s.left + s.right) as f32 / 2.0 - w / 2.0, (s.top + s.bottom) as f32 / 2.0 - h / 2.0);
        self.sheet.open(cx, x as i32, y as i32, w, h, false);
        self.paint(cx);
        self.sheet.surf.show(true);
    }

    /// Smaller when there are many.
    fn cell_size(&self, cx: &Cx) -> f32 {
        let f = cx.scale;
        let room = cx.width() as f32 - (2.0 * PAD + 40.0) * f;
        (CELL * f).min(room / self.all.len().max(1) as f32)
    }

    fn cell(&self, cx: &Cx, i: usize) -> Rect {
        let (f, g, s) = (cx.scale, self.sheet.glass(cx), self.cell_size(cx));
        let x = g.x + (g.w - s * self.all.len() as f32) / 2.0;
        Rect::new(x + i as f32 * s, g.y + PAD * f, s, s)
    }

    fn at(&self, cx: &Cx, x: i32, y: i32) -> Option<usize> {
        (0..self.all.len()).find(|i| self.cell(cx, *i).contains(x as f32, y as f32))
    }

    pub fn moved(&mut self, cx: &Cx, x: i32, y: i32) {
        // Asked of the screen, for the sheet itself moves a little as it opens.
        if self.pointer == pointer() {
            return;
        }
        if let Some(i) = self.at(cx, x, y).filter(|i| *i != self.hot) {
            self.hot = i;
            self.sheet.dirty = true;
        }
    }

    /// Clicked on a program?
    pub fn click(&mut self, cx: &Cx, x: i32, y: i32) -> bool {
        let at = self.at(cx, x, y);
        self.hot = at.unwrap_or(self.hot);
        at.is_some()
    }

    pub fn paint(&mut self, cx: &mut Cx) {
        let cells: Vec<Rect> = (0..self.all.len()).map(|i| self.cell(cx, i)).collect();
        let (all, names, hot) = (&self.all, &self.names, self.hot);
        self.sheet.paint(cx, Some(30.0 * cx.scale), |c, cx, _, g| {
            let (f, ink) = (cx.scale, cx.ink());
            for (i, r) in cells.iter().enumerate() {
                if i == hot {
                    c.rrect(r.grow(-1.0 * f), 20.0 * f, ink.alpha(0.16));
                }
                let s = r.w * ICON / CELL;
                let icon = Rect::new(r.x + (r.w - s) / 2.0, r.y + (r.h - s) / 2.0, s, s);
                cx.draw_icon(c, &all[i].target, &names[i], icon, 1.0);
            }
            if let (Some(name), Some(r)) = (names.get(hot), cells.get(hot)) {
                let m = cx.text.get(name, 13.0 * f, true, g.w - 24.0 * f);
                let w = m.w as f32;
                let x = (r.x + (r.w - w) / 2.0).clamp(g.x + 12.0 * f, (g.right() - w - 12.0 * f).max(g.x));
                c.mask(&m, x, r.bottom() + 9.0 * f, ink);
            }
        });
    }
}
