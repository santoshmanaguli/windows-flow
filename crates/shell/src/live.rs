//! Live activities, as macOS has them since 27.3: what is going on right now, as small ovals
//! in the menu bar, and more of it on a card that opens below.

use crate::{
    cx::{Cx, Material},
    glyph,
    sheet::Sheet,
    worker::{Media, Sound},
};
use flow_core::timer::show;
use flow_paint::{Canvas, Color, Rect};
use std::time::{Duration, Instant};
use windows::{
    core::{w, Result},
    Win32::UI::Input::KeyboardAndMouse::VK_ESCAPE,
};

pub const ORANGE: Color = Color::rgb(0xff9f0a);
const WIDTH: f32 = 300.0;
const HEIGHT: f32 = 118.0;

/// A timer that runs, waits or has rung.
#[derive(Clone, Copy)]
pub struct Countdown {
    pub all: u32,
    end: Instant,
    /// What was left when it was stopped.
    held: Option<Duration>,
}

impl Countdown {
    pub fn new(seconds: u32) -> Self {
        Self { all: seconds, end: Instant::now() + Duration::from_secs(seconds as u64), held: None }
    }
    fn rest(&self) -> Duration {
        self.held.unwrap_or_else(|| self.end.saturating_duration_since(Instant::now()))
    }
    /// Whole seconds, rounded up, so that it says 0 only when it is over.
    pub fn left(&self) -> u32 {
        self.rest().as_millis().div_ceil(1000) as u32
    }
    pub fn over(&self) -> bool {
        self.rest().is_zero()
    }
    pub fn runs(&self) -> bool {
        self.held.is_none() && !self.over()
    }
    fn toggle(&mut self) {
        match self.held.take() {
            Some(rest) => self.end = Instant::now() + rest,
            None => self.held = Some(self.rest()),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum What {
    Playing,
    Timer,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Part {
    Back,
    Play,
    Next,
    Hold,
    Cancel,
}

pub struct Live {
    pub sheet: Sheet,
    pub media: Media,
    pub timer: Option<Countdown>,
    /// Told to go away until something else plays.
    hidden: bool,
    what: What,
    hot: Option<Part>,
}

impl Live {
    pub fn new() -> Result<Self> {
        Ok(Self {
            sheet: Sheet::new(w!("Windows Flow Live Activity"), Material::Thick)?,
            media: Media::default(),
            timer: None,
            hidden: false,
            what: What::Playing,
            hot: None,
        })
    }

    pub fn heard(&mut self, media: Media) {
        if !media.playing || media.title != self.media.title && self.media.title.is_empty() {
            self.hidden = false;
        }
        self.media = media;
        self.sheet.dirty = self.sheet.open;
    }

    /// What the bar has to show, from right to left.
    pub fn now(&self, cx: &Cx) -> Vec<What> {
        let card = self.sheet.open.then_some(self.what);
        let plays = self.media.playing && !self.hidden || self.media.there && card == Some(What::Playing);
        let mut all = Vec::new();
        if plays && cx.cfg.live {
            all.push(What::Playing);
        }
        if self.timer.is_some() {
            all.push(What::Timer);
        }
        all
    }

    pub fn hide(&mut self, what: What) {
        match what {
            What::Playing => self.hidden = true,
            What::Timer => self.timer = None,
        }
        self.sheet.close();
    }

    /// Open the card with its middle at `x`.
    pub fn open(&mut self, cx: &mut Cx, what: What, x: i32, y: i32) {
        self.what = what;
        self.hot = None;
        let (w, h) = (WIDTH * cx.scale, HEIGHT * cx.scale);
        self.sheet.open(cx, x - w as i32 / 2, y, w, h, false);
        self.paint(cx);
        self.sheet.appear();
    }

    fn parts(&self, cx: &Cx) -> Vec<(Part, Rect)> {
        let (f, g) = (cx.scale, self.sheet.glass(cx));
        let row =
            |i: f32, w: f32, x: f32| Rect::new(g.x + (x + i * w) * f, g.bottom() - 46.0 * f, w * f, 34.0 * f);
        match self.what {
            What::Playing => vec![
                (Part::Back, row(0.0, 52.0, WIDTH / 2.0 - 78.0)),
                (Part::Play, row(1.0, 52.0, WIDTH / 2.0 - 78.0)),
                (Part::Next, row(2.0, 52.0, WIDTH / 2.0 - 78.0)),
            ],
            What::Timer => {
                let half = |i: f32| {
                    let w = (WIDTH - 42.0) / 2.0;
                    Rect::new(g.x + (16.0 + i * (w + 10.0)) * f, g.bottom() - 46.0 * f, w * f, 32.0 * f)
                };
                if self.timer.is_some_and(|t| t.over()) {
                    vec![(Part::Cancel, Rect { w: (WIDTH - 32.0) * f, ..half(0.0) })]
                } else {
                    vec![(Part::Cancel, half(0.0)), (Part::Hold, half(1.0))]
                }
            }
        }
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
        self.sheet.dirty |= self.hot.take().is_some();
    }

    pub fn click(&mut self, cx: &Cx, x: i32, y: i32) {
        match self.at(cx, x, y) {
            Some(Part::Back) => cx.workers.sound(Sound::Player(-1)),
            Some(Part::Play) => cx.workers.sound(Sound::Player(0)),
            Some(Part::Next) => cx.workers.sound(Sound::Player(1)),
            Some(Part::Hold) => self.timer.iter_mut().for_each(Countdown::toggle),
            Some(Part::Cancel) => self.hide(What::Timer),
            None => {}
        }
        self.sheet.dirty = true;
    }

    pub fn key(&mut self, key: u16) {
        if key == VK_ESCAPE.0 {
            self.sheet.close();
        }
    }

    pub fn paint(&mut self, cx: &mut Cx) {
        let (parts, hot, what) = (self.parts(cx), self.hot, self.what);
        let (media, timer) = (self.media.clone(), self.timer);
        self.sheet.paint(cx, Some(26.0 * cx.scale), |c, cx, _, g| {
            let (f, ink) = (cx.scale, cx.ink());
            let mut words = |c: &mut Canvas, x: f32, y: f32, room: f32, size: f32, bold, text: &str, tone| {
                let m = cx.text.get(text, size * f, bold, room);
                c.mask(&m, x, y - m.h as f32 / 2.0, tone);
            };
            match what {
                What::Playing => {
                    let art = Rect::new(g.x + 16.0 * f, g.y + 14.0 * f, 44.0 * f, 44.0 * f);
                    c.rrect(art, 10.0 * f, ink.alpha(0.12));
                    glyph::note(c, (art.x + 22.0 * f, art.y + 22.0 * f), f, ink.alpha(0.85));
                    let (x, room) = (art.right() + 12.0 * f, g.right() - art.right() - 58.0 * f);
                    let title = if media.title.is_empty() { "Not Playing" } else { &media.title };
                    let y = art.y + if media.artist.is_empty() { 22.0 } else { 13.0 } * f;
                    words(c, x, y, room, 14.0, true, title, ink);
                    words(c, x, art.y + 32.0 * f, room, 12.5, false, &media.artist, ink.alpha(0.6));
                    beats(
                        c,
                        (g.right() - 30.0 * f, art.y + 22.0 * f),
                        f * 1.5,
                        media.playing,
                        ink.alpha(0.8),
                    );
                }
                What::Timer => {
                    let t = timer.unwrap_or(Countdown::new(0));
                    let o = (g.x + 40.0 * f, g.y + 36.0 * f);
                    c.arc(o, 17.0 * f, 3.4 * f, 0.0, std::f32::consts::PI, ORANGE.alpha(0.25));
                    let part = t.rest().as_secs_f32() / t.all.max(1) as f32;
                    let half = part.clamp(0.0, 1.0) * std::f32::consts::PI;
                    if half > 0.01 {
                        // It empties clockwise from the top.
                        c.arc(o, 17.0 * f, 3.4 * f, -std::f32::consts::FRAC_PI_2 - half, half, ORANGE);
                    }
                    glyph::timer(c, o, f * 0.8, ORANGE);
                    let name = if t.over() { "Time is up".into() } else { format!("Timer, {}", show(t.all)) };
                    words(c, g.x + 72.0 * f, g.y + 24.0 * f, 200.0 * f, 12.5, false, &name, ink.alpha(0.6));
                    words(c, g.x + 72.0 * f, g.y + 46.0 * f, 200.0 * f, 25.0, true, &show(t.left()), ink);
                }
            }
            for (p, r) in &parts {
                let (o, over) = ((r.x + r.w / 2.0, r.y + r.h / 2.0), hot == Some(*p));
                match p {
                    Part::Back | Part::Play | Part::Next => {
                        if over {
                            c.rrect(*r, r.h / 2.0, ink.alpha(0.09));
                        }
                        let turn = (*p == Part::Next) as i32 - (*p == Part::Back) as i32;
                        glyph::transport(c, o, f * 1.15, turn, media.playing, ink);
                    }
                    Part::Hold | Part::Cancel => {
                        let runs = timer.is_some_and(|t| t.runs());
                        let (text, fill, tone) = match p {
                            Part::Hold if runs => ("Pause", ORANGE.alpha(0.22), ORANGE),
                            Part::Hold => ("Resume", ORANGE.alpha(0.22), ORANGE),
                            _ if timer.is_some_and(|t| t.over()) => ("Stop", ORANGE, Color::rgb(0x1b1c20)),
                            _ => ("Cancel", ink.alpha(0.12), ink),
                        };
                        c.rrect(*r, r.h / 2.0, fill);
                        if over {
                            c.rrect(*r, r.h / 2.0, ink.alpha(0.08));
                        }
                        let m = cx.text.get(text, 13.0 * f, true, r.w);
                        c.mask(&m, o.0 - m.w as f32 / 2.0, o.1 - m.h as f32 / 2.0, tone);
                    }
                }
            }
        });
    }
}

/// The bars of a sound that plays. They stand still: a bar that dances all day long would
/// keep the computer awake for nothing.
pub fn beats(c: &mut Canvas, o: (f32, f32), f: f32, playing: bool, ink: Color) {
    for (i, tall) in [5.0, 9.0, 6.5, 10.0, 4.5].into_iter().enumerate() {
        let tall = if playing { tall } else { 2.0 } * f;
        let x = o.0 + (i as f32 - 2.0) * 3.0 * f;
        c.rrect(Rect::new(x - 0.8 * f, o.1 - tall / 2.0, 1.6 * f, tall), 0.8 * f, ink);
    }
}
