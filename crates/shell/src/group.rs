//! Several windows that go or come together: Win+D, Win+M, three fingers on the touchpad.
//!
//! One funnel each would be too much to look at and to draw. So each window shrinks into
//! its icon in one piece, all of them on one stage in the right order. That is one picture
//! per window, which every computer manages at every refresh of the screen.

use crate::{
    apps,
    genie::{free_area, screen_of},
    stage::{frame, moved, Picture, Stage},
};
use flow_core::genie::{fit, together, Area};
use std::time::Instant;
use windows::{
    core::w,
    Win32::{Foundation::*, UI::WindowsAndMessaging::*},
};

const TIME: f32 = 0.38;
/// Nobody can tell more of them apart.
const MOST: usize = 6;
/// So long after the last window came nobody else is expected.
const PATIENCE: f32 = 0.05;
/// The same while there was only a sign that they will come.
const HOPE: f32 = 0.2;

pub struct Member {
    pub window: HWND,
    /// Where it stands on the screen.
    pub place: RECT,
    pub icon: RECT,
}

struct Actor {
    window: HWND,
    place: Area,
    icon: Area,
    picture: Picture,
}

pub struct Group {
    stage: Stage,
    members: Vec<Member>,
    actors: Vec<Actor>,
    pub inward: bool,
    /// 0 in their places, 1 in the icons.
    q: f32,
    /// Time since it last changed direction, and `q` at that moment.
    t: f32,
    from: f32,
    /// The order of the members is the one on the screen.
    ordered: bool,
    /// At least one is back.
    any: bool,
    /// Waiting for more windows to come back, this long already.
    waiting: Option<f32>,
    pub frames: u32,
    pub late: u32,
    pub start: f32,
    pub longest: f32,
}

fn main_screen() -> RECT {
    screen_of(&RECT { right: 1, bottom: 1, ..Default::default() })
}

/// The empty desktop, made while there is time and shown when the windows come back.
pub fn prepare() -> Option<Stage> {
    let mut s = Stage::wallpaper(free_area(main_screen()), w!("Windows Flow Return"), false)?;
    s.through();
    Some(s)
}

impl Group {
    /// Just minimised, the front one first.
    pub fn going(members: Vec<Member>, ours: &[HWND]) -> Option<Self> {
        let begin = Instant::now();
        let stage = Stage::clear(free_area(main_screen()))?;
        let mut g = Self::new(stage, members, true);
        g.cast();
        g.draw();
        g.stage.show(ours);
        g.start = begin.elapsed().as_secs_f32() * 1000.0;
        Some(g)
    }

    /// The first of them is back already. The others follow in a moment, unseen.
    /// `ordered`: the members are in the order they had, the front one first.
    pub fn coming(
        members: Vec<Member>,
        ordered: bool,
        ready: Option<Stage>,
        q: f32,
        ours: &[HWND],
    ) -> Option<Self> {
        let begin = Instant::now();
        let area = free_area(main_screen());
        let mut stage = match ready.filter(|s| s.area == area) {
            Some(mut s) => {
                // At once, for the windows are coming already.
                s.show(ours);
                s
            }
            None => prepare()?,
        };
        let others: Vec<HWND> =
            apps::shown().into_iter().filter(|h| members.iter().all(|m| m.window != *h)).collect();
        stage.add(&others);
        stage.show(ours);
        let mut g = Self::new(stage, members, false);
        g.ordered = ordered;
        g.q = q;
        g.from = q;
        g.waiting = Some(0.0);
        g.start = begin.elapsed().as_secs_f32() * 1000.0;
        Some(g)
    }

    fn new(stage: Stage, members: Vec<Member>, inward: bool) -> Self {
        let q = if inward { 0.0 } else { 1.0 };
        let (actors, waiting) = (Vec::new(), None);
        Self {
            stage,
            members,
            actors,
            inward,
            q,
            t: 0.0,
            from: q,
            ordered: true,
            any: false,
            waiting,
            frames: 0,
            late: 0,
            start: 0.0,
            longest: 0.0,
        }
    }

    pub fn has(&self, h: HWND) -> bool {
        self.members.iter().any(|m| m.window == h)
    }

    pub fn windows(&self) -> Vec<HWND> {
        self.members.iter().map(|m| m.window).collect()
    }

    pub fn len(&self) -> usize {
        self.members.len()
    }

    pub fn q(&self) -> f32 {
        self.q
    }

    pub fn take_members(&mut self) -> Vec<Member> {
        std::mem::take(&mut self.members)
    }

    /// One more, behind the others. False if it is too late for that.
    pub fn join(&mut self, m: Member) -> bool {
        if !self.inward || self.q > 0.5 {
            return false;
        }
        self.members.push(m);
        self.cast();
        self.draw();
        true
    }

    /// One of those we wait for has come.
    pub fn came(&mut self) {
        self.any = true;
        if let Some(t) = &mut self.waiting {
            *t = 0.0;
        }
    }

    /// The windows went again while they were still coming.
    pub fn turn(&mut self) {
        if self.waiting.take().is_some() {
            self.q = 1.0;
        }
        self.inward = true;
        self.t = 0.0;
        self.from = self.q;
    }

    /// Pictures of the members, those in front last, because later ones lie above.
    fn cast(&mut self) {
        let area = self.stage.area;
        let on_stage = |r: RECT| {
            let r = moved(r, -area.left, -area.top);
            [r.left as f32, r.top as f32, r.right as f32, r.bottom as f32]
        };
        let mut seen = Vec::new();
        for m in &self.members {
            let r = m.place;
            if r.left < area.right && r.right > area.left && r.top < area.bottom && r.bottom > area.top {
                seen.push(m);
            }
            let fills =
                r.left <= area.left && r.right >= area.right && r.top <= area.top && r.bottom >= area.bottom;
            // Nothing can be seen behind this one.
            if fills || seen.len() == MOST {
                break;
            }
        }
        self.actors.clear();
        for m in seen.into_iter().rev() {
            let Some(picture) = Picture::new(self.stage.surf.hwnd, m.window) else { continue };
            let (size, r) = (picture.size(), m.place);
            // Minimised before anyone looked: there is no picture of its inside.
            if size.cx * 2 < r.right - r.left || size.cy * 2 < r.bottom - r.top {
                continue;
            }
            let place = on_stage(r);
            self.actors.push(Actor { window: m.window, place, icon: fit(place, on_stage(m.icon)), picture });
        }
    }

    /// Everybody is back who will come: the right order is known now. Returns how many.
    pub fn begin(&mut self) -> usize {
        self.members.retain(|m| unsafe { !IsIconic(m.window).as_bool() });
        // Explorer puts them in their old order only at the end, so what we remember is better.
        if !self.ordered {
            let order = apps::shown();
            self.members.sort_by_key(|m| order.iter().position(|o| *o == m.window));
        }
        self.members.iter_mut().for_each(|m| m.place = frame(m.window));
        self.waiting = None;
        self.cast();
        self.draw();
        self.members.len()
    }

    /// Time to `begin`?
    pub fn complete(&mut self, dt: f32) -> bool {
        let Some(t) = &mut self.waiting else { return false };
        *t += dt;
        let all = self.members.iter().all(|m| unsafe { !IsIconic(m.window).as_bool() });
        all || *t > if self.any { PATIENCE } else { HOPE }
    }

    pub fn waits(&self) -> bool {
        self.waiting.is_some()
    }

    /// False when it is over.
    pub fn step(&mut self, dt: f32, passed: f32, late: bool) -> bool {
        if self.frames > 0 {
            self.longest = self.longest.max(passed * 1000.0);
            self.late += late as u32;
        }
        self.frames += 1;
        self.t = (self.t + dt / TIME).min(1.0);
        self.q = together(self.from, if self.inward { 1.0 } else { 0.0 }, self.t);
        if self.t >= 1.0 {
            return false;
        }
        if !self.inward {
            // The dock and the bar may still be making room for them.
            let area = self.stage.area;
            for a in &mut self.actors {
                let r = moved(frame(a.window), -area.left, -area.top);
                a.place = [r.left as f32, r.top as f32, r.right as f32, r.bottom as f32];
            }
        }
        self.draw();
        true
    }

    fn draw(&self) {
        // They fade only near the icons, so that nothing shines through on the way.
        let strength = 1.0 - ((self.q - 0.86) / 0.12).clamp(0.0, 1.0);
        for a in &self.actors {
            let v: [i32; 4] =
                std::array::from_fn(|i| (a.place[i] + (a.icon[i] - a.place[i]) * self.q).round() as i32);
            let [left, top, right, bottom] = v;
            a.picture.put(RECT { left, top, right, bottom }, None, strength);
        }
    }
}
