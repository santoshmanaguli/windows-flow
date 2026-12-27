//! `windows-flow --speed`: shows every movement once, by itself, and writes down how
//! smooth it was. For finding out why it is slow on somebody's computer.

use std::time::Instant;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Do {
    Nothing,
    /// The pointer over the dock, from 0 to 1.
    Dock(f32),
    LeaveDock,
    Panel(bool),
    Settings(bool),
    /// Into the dock; true is in one piece, without the mesh.
    In(bool),
    Back,
    /// The same with the picture of the largest window on the screen.
    BigIn(bool),
    BigBack(bool),
    BigZoom,
    /// All windows at once, into the dock or back.
    Several(bool),
    Mission(bool),
    End,
}

/// What starts when, in seconds, and under which name it is written down.
const PLAN: [(f32, &str, Do); 21] = [
    (0.0, "rest", Do::Nothing),
    (1.0, "dock wave", Do::Dock(0.0)),
    (4.0, "dock leaves", Do::LeaveDock),
    (4.8, "control centre", Do::Panel(true)),
    (5.6, "control centre", Do::Panel(false)),
    (6.2, "settings open", Do::Settings(true)),
    (7.2, "small in", Do::In(false)),
    (8.0, "small out", Do::Back),
    (8.8, "settings close", Do::Settings(false)),
    (9.4, "big in", Do::BigIn(false)),
    (10.2, "big out", Do::BigBack(false)),
    (11.0, "big in", Do::BigIn(false)),
    (11.8, "big out", Do::BigBack(false)),
    (12.6, "big in, whole", Do::BigIn(true)),
    (13.4, "big out, whole", Do::BigBack(true)),
    (14.2, "big grows", Do::BigZoom),
    (14.9, "several in", Do::Several(true)),
    (15.6, "several out", Do::Several(false)),
    (16.4, "mission control", Do::Mission(true)),
    (17.4, "mission control", Do::Mission(false)),
    (18.4, "", Do::End),
];

#[derive(Clone, Copy, Default)]
struct Sum {
    frames: u32,
    missed: u32,
    work: f32,
    worst_work: f32,
    worst_gap: f32,
}

pub struct Speed {
    begin: Instant,
    at: usize,
    sums: Vec<(&'static str, Sum)>,
}

impl Speed {
    pub fn new() -> Self {
        Self { begin: Instant::now(), at: 0, sums: Vec::new() }
    }

    /// What is to be done now.
    pub fn next(&mut self) -> Do {
        let t = self.begin.elapsed().as_secs_f32();
        if self.at + 1 < PLAN.len() && t >= PLAN[self.at + 1].0 {
            self.at += 1;
            if !matches!(PLAN[self.at].2, Do::Dock(_)) {
                return PLAN[self.at].2;
            }
        }
        match PLAN[self.at].2 {
            // Three times there and back.
            Do::Dock(_) => Do::Dock(0.5 - 0.5 * ((t - PLAN[self.at].0) * std::f32::consts::TAU).cos()),
            _ => Do::Nothing,
        }
    }

    /// One picture: the time since the last one and the time we needed, in milliseconds.
    pub fn frame(&mut self, gap: f32, work: f32, period: f32) {
        let name = PLAN[self.at].1;
        if self.sums.iter().all(|s| s.0 != name) {
            self.sums.push((name, Sum::default()));
        }
        let Some((_, s)) = self.sums.iter_mut().find(|s| s.0 == name) else { return };
        s.frames += 1;
        s.missed += ((gap / period).round() as u32).saturating_sub(1);
        s.work += work;
        s.worst_work = s.worst_work.max(work);
        s.worst_gap = s.worst_gap.max(gap);
    }

    pub fn report(&self, about: &str) -> String {
        let mut text = format!(
            "{about}\n{:<20}{:>8}{:>8}{:>10}{:>10}{:>10}\n",
            "", "frames", "missed", "ms each", "worst", "longest"
        );
        for (name, s) in self.sums.iter().filter(|s| !s.0.is_empty()) {
            let each = s.work / s.frames.max(1) as f32;
            text += &format!(
                "{name:<20}{:>8}{:>8}{each:>10.2}{:>10.2}{:>10.1}\n",
                s.frames, s.missed, s.worst_work, s.worst_gap
            );
        }
        text
    }
}
