use crate::{scale, Color};

pub(crate) struct Level {
    pub w: i32,
    pub h: i32,
    px: Vec<u32>,
}

impl Level {
    /// Blend of the four pixels around `u`, `v`.
    #[inline(always)]
    pub fn sample(&self, u: f32, v: f32) -> u32 {
        let (x, y) = ((u as i32).min(self.w - 1), (v as i32).min(self.h - 1));
        let fx = ((u - x as f32).min(1.0) * 256.0) as u32;
        let fy = ((v - y as f32).min(1.0) * 256.0) as u32;
        let (x1, y1) = ((x + 1).min(self.w - 1), (y + 1).min(self.h - 1));
        let at = |x: i32, y: i32| self.px[(y * self.w + x) as usize];
        let top = lerp(at(x, y), at(x1, y), fx);
        lerp(top, lerp(at(x, y1), at(x1, y1), fx), fy)
    }

    fn half(&self) -> Level {
        let (w, h) = ((self.w / 2).max(1), (self.h / 2).max(1));
        let mut px = Vec::with_capacity((w * h) as usize);
        for y in 0..h {
            for x in 0..w {
                let at = |dx: i32, dy: i32| {
                    let (x, y) = ((2 * x + dx).min(self.w - 1), (2 * y + dy).min(self.h - 1));
                    self.px[(y * self.w + x) as usize]
                };
                let four = [at(0, 0), at(1, 0), at(0, 1), at(1, 1)];
                let mut out = 0;
                for shift in [0, 8, 16, 24] {
                    let sum: u32 = four.iter().map(|p| p >> shift & 255).sum();
                    out |= (sum + 2) / 4 << shift;
                }
                px.push(out);
            }
        }
        Level { w, h, px }
    }
}

#[inline(always)]
fn lerp(a: u32, b: u32, t: u32) -> u32 {
    if a == b {
        a
    } else {
        scale(a, 256 - t) + scale(b, t)
    }
}

/// A picture kept at several sizes, so that small icons stay sharp and cheap.
pub struct Image {
    levels: Vec<Level>,
}

impl Image {
    /// `px` is premultiplied 0xAARRGGBB, top row first.
    pub fn new(w: i32, h: i32, px: Vec<u32>) -> Self {
        assert!(w > 0 && h > 0 && px.len() == (w * h) as usize);
        let mut levels = vec![Level { w, h, px }];
        while levels.last().is_some_and(|l| l.w.min(l.h) > 24) {
            let next = levels.last().unwrap().half();
            levels.push(next);
        }
        Self { levels }
    }

    /// Fix pictures whose colours were not multiplied by their opacity, and old ones
    /// that have no opacity at all.
    pub fn repair(px: &mut [u32]) {
        if px.iter().all(|p| p >> 24 == 0) {
            px.iter_mut().filter(|p| **p != 0).for_each(|p| *p |= 0xff00_0000);
            return;
        }
        let straight = px.iter().any(|p| {
            let a = p >> 24;
            (p >> 16 & 255) > a || (p >> 8 & 255) > a || (p & 255) > a
        });
        if straight {
            for p in px {
                *p = Color { a: (*p >> 24) as u8, ..Color::rgb(*p & 0xff_ffff) }.premul();
            }
        }
    }

    pub(crate) fn level(&self, size: f32) -> &Level {
        let fits = |l: &&Level| l.w.max(l.h) as f32 >= size;
        self.levels.iter().rev().find(fits).unwrap_or(&self.levels[0])
    }
}

/// Coverage of a piece of text, one byte per pixel.
pub struct Mask {
    pub w: i32,
    pub h: i32,
    pub data: Vec<u8>,
}

/// The wallpaper, tiny and blurred, stretched over the whole screen.
pub struct Backdrop {
    level: Level,
    /// Small pixels per screen pixel.
    sx: f32,
    sy: f32,
}

impl Backdrop {
    pub fn plain(c: Color) -> Self {
        Self { level: Level { w: 1, h: 1, px: vec![c.premul() | 0xff00_0000] }, sx: 0.0, sy: 0.0 }
    }

    /// `px` is a small opaque copy of what is on a screen of `sw` by `sh` pixels.
    pub fn new(w: i32, h: i32, mut px: Vec<u32>, sw: i32, sh: i32, tint: Color, vivid: f32) -> Self {
        assert!(w > 0 && h > 0 && px.len() == (w * h) as usize);
        for _ in 0..3 {
            blur(&mut px, w as usize, h as usize, 3);
        }
        for p in &mut px {
            let c = [16, 8, 0].map(|s| (*p >> s & 255) as f32);
            let grey = c[0] * 0.3 + c[1] * 0.59 + c[2] * 0.11;
            let [r, g, b] = c.map(|v| (grey + (v - grey) * vivid).clamp(0.0, 255.0) as u8);
            let t = tint.a as f32 / 255.0;
            *p = Color { r, g, b, a: 255 }.mix(Color { a: 255, ..tint }, t).premul();
        }
        Self { level: Level { w, h, px }, sx: w as f32 / sw.max(1) as f32, sy: h as f32 / sh.max(1) as f32 }
    }

    /// `n` pixels of the screen starting at `x`, `y`.
    fn line(&self, x: i32, y: i32, n: i32, out: &mut Vec<u32>) {
        let v = ((y as f32 + 0.5) * self.sy - 0.5).max(0.0);
        out.clear();
        out.extend(
            (x..x + n)
                .map(|x| self.level.sample(((x as f32 + 0.5) * self.sx - 0.5).max(0.0), v) | 0xff00_0000),
        );
    }

    /// The part of the screen under a window at `x`, `y`, ready for [`crate::Canvas::glass`].
    pub fn strip(&self, x: i32, y: i32, w: i32, h: i32) -> Vec<u32> {
        let (mut all, mut line) = (Vec::with_capacity((w * h) as usize), Vec::new());
        for row in y..y + h {
            self.line(x, row, w, &mut line);
            all.extend_from_slice(&line);
        }
        all
    }
}

/// Box blur in both directions, edges repeated.
fn blur(px: &mut [u32], w: usize, h: usize, r: usize) {
    let mut line = Vec::new();
    let mut pass = |start: usize, step: usize, n: usize| {
        line.clear();
        line.extend((0..n).map(|i| px[start + i * step]));
        for i in 0..n {
            let (mut sum, count) = ([0u32; 3], (2 * r + 1) as u32);
            for j in 0..=2 * r {
                let p = line[(i + j).saturating_sub(r).min(n - 1)];
                sum[0] += p >> 16 & 255;
                sum[1] += p >> 8 & 255;
                sum[2] += p & 255;
            }
            let [r, g, b] = sum.map(|s| s / count);
            px[start + i * step] = 0xff00_0000 | r << 16 | g << 8 | b;
        }
    };
    (0..h).for_each(|y| pass(y * w, 1, w));
    (0..w).for_each(|x| pass(x, w, h));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_icons_without_opacity_become_visible() {
        let mut px = [0x00ff0000, 0];
        Image::repair(&mut px);
        assert_eq!(px, [0xffff0000, 0]);
    }

    #[test]
    fn straight_alpha_is_multiplied_once() {
        let mut px = [0x80ffffff, 0xff000000];
        Image::repair(&mut px);
        assert_eq!(px[0], 0x80808080);
        let again = px;
        Image::repair(&mut px);
        assert_eq!(px, again);
    }

    #[test]
    fn backdrop_covers_the_screen_and_beyond() {
        let b = Backdrop::new(4, 4, vec![0xff808080; 16], 1366, 768, Color::BLACK.alpha(0.0), 1.0);
        let mut line = Vec::new();
        b.line(-50, 2000, 1500, &mut line);
        assert!(line.len() == 1500 && line.iter().all(|p| p >> 24 == 255));
    }

    #[test]
    fn tiny_pictures_work() {
        let i = Image::new(1, 1, vec![0xffffffff]);
        assert_eq!(i.level(100.0).sample(5.0, 5.0), 0xffffffff);
    }
}
