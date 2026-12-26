//! The panel under the clock: the time, the date and a month to leaf through.

use crate::{
    apps,
    cx::{Cx, Material},
    sheet::Sheet,
    win::from_wide,
};
use taranga_core::cal;
use taranga_paint::{Color, Rect};
use windows::{
    core::{w, Result, PCWSTR},
    Win32::{
        Foundation::SYSTEMTIME, Globalization::*, System::SystemInformation::GetLocalTime,
        UI::Input::KeyboardAndMouse::*,
    },
};

const WIDTH: f32 = 308.0;
const PAD: f32 = 18.0;
const HEAD: f32 = 84.0;
const TITLE: f32 = 36.0;
const NAMES: f32 = 24.0;
const ROW: f32 = 34.0;
const FOOT: f32 = 50.0;
const TODAY: Color = Color::rgb(0xff3b30);

#[derive(Clone, Copy, Debug, PartialEq)]
enum Part {
    Back,
    Title,
    Next,
    Notifications,
}

pub struct Calendar {
    pub sheet: Sheet,
    /// The month on show.
    month: (i32, u32),
    /// Weekday that starts the week here, 0 is Sunday.
    first: u32,
    hot: Option<Part>,
}

impl Calendar {
    pub fn new() -> Result<Self> {
        Ok(Self {
            sheet: Sheet::new(w!("Taranga Calendar"), Material::Thick)?,
            month: (2026, 1),
            first: 0,
            hot: None,
        })
    }

    pub fn open(&mut self, cx: &mut Cx, y: i32) {
        let f = cx.scale;
        let now = unsafe { GetLocalTime() };
        self.month = (now.wYear as i32, now.wMonth as u32);
        self.first = first_weekday();
        self.hot = None;
        let (w, h) = (WIDTH * f, (HEAD + TITLE + NAMES + 6.0 * ROW + FOOT) * f);
        self.sheet.open(cx, cx.screen.right - (w + 8.0 * f) as i32, y, w, h, false);
        self.paint(cx);
        self.sheet.appear();
    }

    fn parts(&self, cx: &Cx) -> [(Part, Rect); 4] {
        let (f, g) = (cx.scale, self.sheet.glass(cx));
        let at = |x: f32, y: f32, w: f32, h: f32| Rect::new(g.x + x * f, g.y + y * f, w * f, h * f);
        let y = HEAD + 4.0;
        [
            (Part::Back, at(WIDTH - PAD - 62.0, y, 28.0, 28.0)),
            (Part::Next, at(WIDTH - PAD - 28.0, y, 28.0, 28.0)),
            (Part::Title, at(PAD - 8.0, y, 190.0, 28.0)),
            (Part::Notifications, at(PAD, HEAD + TITLE + NAMES + 6.0 * ROW + 6.0, WIDTH - 2.0 * PAD, 30.0)),
        ]
    }

    fn at(&self, cx: &Cx, x: i32, y: i32) -> Option<Part> {
        self.parts(cx).into_iter().find(|p| p.1.contains(x as f32, y as f32)).map(|p| p.0)
    }

    pub fn moved(&mut self, cx: &Cx, x: i32, y: i32) {
        let hot = self.at(cx, x, y);
        if hot != self.hot {
            self.hot = hot;
            self.sheet.dirty = true;
        }
    }

    pub fn left(&mut self) {
        self.hot = None;
        self.sheet.dirty = true;
    }

    fn leaf(&mut self, by: i32) {
        let (y, m) = cal::shift(self.month.0, self.month.1, by);
        if (1601..=9999).contains(&y) {
            self.month = (y, m);
            self.sheet.dirty = true;
        }
    }

    pub fn click(&mut self, cx: &Cx, x: i32, y: i32) {
        match self.at(cx, x, y) {
            Some(Part::Back) => self.leaf(-1),
            Some(Part::Next) => self.leaf(1),
            Some(Part::Title) => {
                let now = unsafe { GetLocalTime() };
                self.month = (now.wYear as i32, now.wMonth as u32);
                self.sheet.dirty = true;
            }
            Some(Part::Notifications) => {
                self.sheet.close();
                apps::open("ms-actioncenter:");
            }
            None => {}
        }
    }

    pub fn wheel(&mut self, by: i32) {
        self.leaf(if by > 0 { -1 } else { 1 });
    }

    pub fn key(&mut self, key: u16) {
        match VIRTUAL_KEY(key) {
            VK_ESCAPE => self.sheet.close(),
            VK_LEFT | VK_UP | VK_PRIOR => self.leaf(-1),
            VK_RIGHT | VK_DOWN | VK_NEXT => self.leaf(1),
            _ => {}
        }
    }

    pub fn paint(&mut self, cx: &mut Cx) {
        let (parts, hot, month, first) = (self.parts(cx), self.hot, self.month, self.first);
        let now = unsafe { GetLocalTime() };
        let h24 = cx.cfg.clock_24h;
        self.sheet.paint(cx, Some(22.0 * cx.scale), |c, cx, _, g| {
            let f = cx.scale;
            let ink = cx.ink();
            let left = g.x + PAD * f;
            let m = cx.text.get(&time(&now, h24), 34.0 * f, true, g.w);
            c.mask(&m, left - f, g.y + 12.0 * f, ink);
            let m = cx.text.get(&date(&now, w!("dddd, d MMMM")), 13.0 * f, false, g.w - 2.0 * PAD * f);
            c.mask(&m, left, g.y + 53.0 * f, ink.alpha(0.6));
            c.rrect(Rect::new(left, g.y + (HEAD - 2.0) * f, g.w - 2.0 * PAD * f, 1.0), 0.0, ink.alpha(0.12));

            for (p, r) in &parts {
                let o = (r.x + r.w / 2.0, r.y + r.h / 2.0);
                let over = hot == Some(*p);
                match p {
                    Part::Title => {
                        if over {
                            c.rrect(*r, r.h / 2.0, ink.alpha(0.07));
                        }
                        let day = SYSTEMTIME {
                            wYear: month.0 as u16,
                            wMonth: month.1 as u16,
                            wDay: 1,
                            ..Default::default()
                        };
                        let m = cx.text.get(&date(&day, w!("MMMM yyyy")), 14.0 * f, true, r.w);
                        c.mask(&m, left, o.1 - m.h as f32 / 2.0, ink);
                    }
                    Part::Back | Part::Next => {
                        if over {
                            c.circle(o, r.w / 2.0, ink.alpha(0.09));
                        }
                        let s = if *p == Part::Back { -f } else { f };
                        c.line((o.0 - 2.2 * s, o.1 - 4.6 * f), (o.0 + 2.4 * s, o.1), 1.7 * f, ink);
                        c.line((o.0 + 2.4 * s, o.1), (o.0 - 2.2 * s, o.1 + 4.6 * f), 1.7 * f, ink);
                    }
                    Part::Notifications => {
                        c.rrect(*r, r.h / 2.0, ink.alpha(if over { 0.13 } else { 0.07 }));
                        let m = cx.text.get("Open Notifications", 13.0 * f, false, r.w);
                        c.mask(&m, o.0 - m.w as f32 / 2.0, o.1 - m.h as f32 / 2.0, ink);
                    }
                }
            }

            let cell = (WIDTH - 2.0 * PAD) / 7.0 * f;
            let centre = |i: usize| left + (i as f32 + 0.5) * cell;
            let top = g.y + (HEAD + TITLE) * f;
            for i in 0..7 {
                let name = weekday_letter((first + i as u32) % 7);
                let m = cx.text.get(&name, 11.0 * f, true, cell);
                c.mask(
                    &m,
                    centre(i) - m.w as f32 / 2.0,
                    top + (NAMES * f - m.h as f32) / 2.0,
                    ink.alpha(0.42),
                );
            }
            let today = (now.wYear as i32, now.wMonth as u32, now.wDay as u32);
            for (i, d) in cal::grid(month.0, month.1, first).into_iter().enumerate() {
                let o = (centre(i % 7), top + (NAMES + ROW * ((i / 7) as f32 + 0.5)) * f);
                let is_today = d == today;
                if is_today {
                    c.circle(o, 14.5 * f, TODAY);
                }
                let weekend = matches!((first as usize + i) % 7, 0 | 6);
                let tone = match (is_today, d.1 == month.1) {
                    (true, _) => Color::WHITE,
                    (_, false) => ink.alpha(0.25),
                    _ => ink.alpha(if weekend { 0.6 } else { 1.0 }),
                };
                let m = cx.text.get(&d.2.to_string(), 13.0 * f, is_today, cell);
                c.mask(&m, o.0 - m.w as f32 / 2.0, o.1 - m.h as f32 / 2.0, tone);
            }
        });
    }
}

/// Written in the language of this Windows.
pub fn date(t: &SYSTEMTIME, how: PCWSTR) -> String {
    let mut buf = [0u16; 80];
    let flags = ENUM_DATE_FORMATS_FLAGS(0);
    let n = unsafe { GetDateFormatEx(PCWSTR::null(), flags, Some(t), how, Some(&mut buf), None) };
    from_wide(&buf[..n.max(0) as usize])
}

pub fn time(t: &SYSTEMTIME, h24: bool) -> String {
    let mut buf = [0u16; 40];
    let how = if h24 { w!("HH:mm") } else { w!("h:mm tt") };
    let n = unsafe { GetTimeFormatEx(PCWSTR::null(), TIME_FORMAT_FLAGS(0), Some(t), how, Some(&mut buf)) };
    from_wide(&buf[..n.max(0) as usize]).to_uppercase()
}

fn weekday_letter(day: u32) -> String {
    // 4 January 1970 was a Sunday.
    let t = SYSTEMTIME { wYear: 1970, wMonth: 1, wDay: 4 + day as u16, ..Default::default() };
    date(&t, w!("ddd")).chars().take(1).collect::<String>().to_uppercase()
}

fn first_weekday() -> u32 {
    let mut buf = [0u16; 4];
    let n = unsafe { GetLocaleInfoEx(PCWSTR::null(), LOCALE_IFIRSTDAYOFWEEK, Some(&mut buf)) };
    // Windows counts from Monday.
    let day = if n > 0 { from_wide(&buf).parse().unwrap_or(6) } else { 6u32 };
    (day + 1) % 7
}
