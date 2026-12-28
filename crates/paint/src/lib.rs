//! Paints into plain memory, premultiplied 0xAARRGGBB, the format Windows wants for
//! see-through windows. Shapes are described by their distance function, which gives
//! smooth edges at any size and any display scaling.
//!
//! Everything clips to the canvas, so callers may draw partly or wholly outside it.
#![forbid(unsafe_code)]

mod font;
mod image;
pub use font::Face;
use image::Level;
pub use image::{Backdrop, Image, Mask};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Color {
    pub const WHITE: Color = Color::rgb(0xffffff);
    pub const BLACK: Color = Color::rgb(0);

    pub const fn rgb(hex: u32) -> Self {
        Self { r: (hex >> 16) as u8, g: (hex >> 8) as u8, b: hex as u8, a: 255 }
    }
    /// The same colour at `a` of its opacity, 0.0..=1.0.
    pub fn alpha(self, a: f32) -> Self {
        Self { a: (self.a as f32 * a.clamp(0.0, 1.0) + 0.5) as u8, ..self }
    }
    pub fn mix(self, other: Self, t: f32) -> Self {
        let m = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t.clamp(0.0, 1.0) + 0.5) as u8;
        Self { r: m(self.r, other.r), g: m(self.g, other.g), b: m(self.b, other.b), a: m(self.a, other.a) }
    }
    /// Brightness as the eye sees it, 0.0..=255.0.
    pub fn luma(self) -> f32 {
        self.r as f32 * 0.3 + self.g as f32 * 0.59 + self.b as f32 * 0.11
    }
    /// Colours `k` times as strong, the same brightness.
    pub fn vivid(self, k: f32) -> Self {
        let l = self.luma();
        let v = |v: u8| (l + (v as f32 - l) * k).clamp(0.0, 255.0) as u8;
        Self { r: v(self.r), g: v(self.g), b: v(self.b), a: self.a }
    }
    /// Darkened as far as needed to be no brighter than `most`.
    pub fn at_most(self, most: f32) -> Self {
        let l = self.luma();
        if l <= most {
            self
        } else {
            Self { a: self.a, ..Color::BLACK.mix(self, most / l) }
        }
    }
    /// Lightened as far as needed to be no darker than `least`.
    pub fn at_least(self, least: f32) -> Self {
        let l = self.luma();
        if l >= least {
            self
        } else {
            Self { a: self.a, ..self.mix(Color::WHITE, (least - l) / (255.0 - l)) }
        }
    }
    pub fn premul(self) -> u32 {
        let a = self.a as u32;
        let m = |c: u8| (c as u32 * a + 127) / 255;
        a << 24 | m(self.r) << 16 | m(self.g) << 8 | m(self.b)
    }
}

/// Multiply all four channels by `k`/256.
#[inline(always)]
pub(crate) fn scale(p: u32, k: u32) -> u32 {
    let rb = ((p & 0x00ff_00ff) * k >> 8) & 0x00ff_00ff;
    let ag = ((p >> 8) & 0x00ff_00ff) * k & 0xff00_ff00;
    rb | ag
}

/// Premultiplied `src` over `dst`.
#[inline(always)]
pub(crate) fn over(dst: u32, src: u32) -> u32 {
    let a = src >> 24;
    if a == 255 || dst == 0 {
        return src;
    }
    // 256 - a - (a > 127) keeps full opacity exact and can never overflow a channel.
    src + scale(dst, 256 - a - (a >> 7))
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }
    pub fn right(&self) -> f32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }
    pub fn grow(&self, d: f32) -> Self {
        Self::new(self.x - d, self.y - d, self.w + 2.0 * d, self.h + 2.0 * d)
    }
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }
    /// Signed distance from a point to this rectangle with rounded corners.
    #[inline(always)]
    fn distance(&self, r: f32, x: f32, y: f32) -> f32 {
        let qx = (x - self.x - self.w / 2.0).abs() - self.w / 2.0 + r;
        let qy = (y - self.y - self.h / 2.0).abs() - self.h / 2.0 + r;
        let (ox, oy) = (qx.max(0.0), qy.max(0.0));
        (ox * ox + oy * oy).sqrt() + qx.max(qy).min(0.0) - r
    }
}

#[inline(always)]
fn coverage(distance: f32) -> f32 {
    (0.5 - distance).clamp(0.0, 1.0)
}

pub struct Canvas<'a> {
    px: &'a mut [u32],
    w: i32,
    h: i32,
}

impl<'a> Canvas<'a> {
    pub fn new(px: &'a mut [u32], w: i32, h: i32) -> Self {
        assert!(w >= 0 && h >= 0 && px.len() >= w as usize * h as usize);
        Self { px, w, h }
    }

    pub fn clear(&mut self) {
        self.px.fill(0);
    }

    fn clip(&self, r: Rect) -> (i32, i32, i32, i32) {
        (
            (r.x.floor() as i32).clamp(0, self.w),
            (r.y.floor() as i32).clamp(0, self.h),
            (r.right().ceil() as i32).clamp(0, self.w),
            (r.bottom().ceil() as i32).clamp(0, self.h),
        )
    }

    #[inline(always)]
    fn row(&mut self, y: i32) -> &mut [u32] {
        let w = self.w as usize;
        &mut self.px[y as usize * w..][..w]
    }

    /// The columns between the corners of `r`. In a row above or below its middle part all
    /// of them are equally far from the edge, so one distance does for the whole row.
    fn between(r: Rect, radius: f32, x0: i32, x1: i32) -> (i32, i32) {
        let from = ((r.x + radius).ceil() as i32).clamp(x0, x1);
        (from, ((r.right() - radius).floor() as i32).clamp(from, x1))
    }

    /// Fill whatever `distance` calls inside, looking only within `bounds`.
    pub fn shape(&mut self, bounds: Rect, c: Color, distance: impl Fn(f32, f32) -> f32) {
        let src = c.premul();
        let (x0, y0, x1, y1) = self.clip(bounds.grow(1.0));
        for y in y0..y1 {
            let row = self.row(y);
            for x in x0..x1 {
                let k = coverage(distance(x as f32 + 0.5, y as f32 + 0.5));
                if k > 0.0 {
                    let p = &mut row[x as usize];
                    *p = over(*p, scale(src, (k * 256.0) as u32));
                }
            }
        }
    }

    /// Visit each pixel of a rounded rectangle with its coverage in 0..=256.
    /// The inside is visited without the cost of the distance function.
    fn each(&mut self, r: Rect, radius: f32, mut f: impl FnMut(&mut u32, i32, i32, u32)) {
        if r.w <= 0.0 || r.h <= 0.0 {
            return;
        }
        let radius = radius.min(r.w / 2.0).min(r.h / 2.0).max(0.0);
        let (x0, y0, x1, y1) = self.clip(r.grow(1.0));
        for y in y0..y1 {
            let cy = y as f32 + 0.5;
            let deep = cy > r.y + radius + 1.0 && cy < r.bottom() - radius - 1.0;
            let inset = if deep { 1.0 } else { radius + 1.0 };
            let s0 = ((r.x + inset).ceil() as i32).clamp(x0, x1);
            let s1 = ((r.right() - inset).floor() as i32).clamp(s0, x1);
            let flat =
                if deep { 256 } else { (coverage((cy - r.y - r.h / 2.0).abs() - r.h / 2.0) * 256.0) as u32 };
            let row = self.row(y);
            for x in (x0..s0).chain(s1..x1) {
                let k = (coverage(r.distance(radius, x as f32 + 0.5, cy)) * 256.0) as u32;
                if k > 0 {
                    f(&mut row[x as usize], x, y, k);
                }
            }
            if flat > 0 {
                for x in s0..s1 {
                    f(&mut row[x as usize], x, y, flat);
                }
            }
        }
    }

    pub fn rrect(&mut self, r: Rect, radius: f32, c: Color) {
        let src = c.premul();
        self.each(r, radius, |p, _, _, k| *p = over(*p, scale(src, k)));
    }

    /// Fill from top colour to bottom colour.
    pub fn gradient(&mut self, r: Rect, radius: f32, top: Color, bottom: Color) {
        self.each(r, radius, |p, _, y, k| {
            let t = (y as f32 + 0.5 - r.y) / r.h;
            *p = over(*p, scale(top.mix(bottom, t).premul(), k))
        });
    }

    /// A line of `width` just inside the edge of a rounded rectangle.
    pub fn outline(&mut self, r: Rect, radius: f32, width: f32, c: Color) {
        self.rim(r, radius, width, c, c);
    }

    /// An outline that changes from one colour at the top to another at the bottom.
    pub fn rim(&mut self, r: Rect, radius: f32, width: f32, top: Color, bottom: Color) {
        if r.w <= 0.0 || r.h <= 0.0 {
            return;
        }
        let radius = radius.min(r.w / 2.0).min(r.h / 2.0);
        let band = radius + width + 1.0;
        let (x0, y0, x1, y1) = self.clip(r.grow(1.0));
        let left = ((r.x + width + 1.0).ceil() as i32).clamp(x0, x1);
        let right = ((r.right() - width - 1.0).floor() as i32).clamp(left, x1);
        let (m0, m1) = Self::between(r, radius, x0, x1);
        for y in y0..y1 {
            let cy = y as f32 + 0.5;
            let src = top.mix(bottom, (cy - r.y) / r.h).premul();
            let row = self.row(y);
            let cover = |x: i32| {
                let edge = r.distance(radius, x as f32 + 0.5, cy);
                (coverage((edge + width / 2.0).abs() - width / 2.0) * 256.0) as u32
            };
            // The middle of a row at the top or foot, for the inside of which this is 0.
            let same = (m0 < m1).then(|| cover((m0 + m1) / 2)).unwrap_or(0);
            if same > 0 && !(cy > r.y + band && cy < r.bottom() - band) {
                let line = scale(src, same);
                row[m0 as usize..m1 as usize].iter_mut().for_each(|p| *p = over(*p, line));
            }
            let mut put = |x: i32| {
                let k = cover(x);
                if k > 0 {
                    let p = &mut row[x as usize];
                    *p = over(*p, scale(src, k));
                }
            };
            // Between the corners only the two ends of a row can be on the line.
            if cy > r.y + band && cy < r.bottom() - band {
                (x0..left).chain(right..x1).for_each(&mut put);
            } else {
                (x0..m0).chain(m1..x1).for_each(&mut put);
            }
        }
    }

    /// Blurred wallpaper. `strip` comes from [`Backdrop::strip`] for this very canvas.
    pub fn glass(&mut self, r: Rect, radius: f32, strip: &[u32]) {
        let w = self.w;
        if strip.len() < (self.w * self.h) as usize {
            return;
        }
        self.each(r, radius, |p, x, y, k| {
            let src = strip[(y * w + x) as usize];
            *p = if k == 256 { src } else { over(*p, scale(src, k)) };
        });
    }

    /// A soft shadow of a rounded rectangle, left out under the rectangle itself.
    pub fn shadow(&mut self, r: Rect, radius: f32, blur: f32, drop: f32, c: Color) {
        let blur = blur.max(1.0);
        let cast = Rect { y: r.y + drop, ..r };
        // Opacity by distance, looked up instead of computed for each pixel.
        const N: usize = 64;
        let table: [u32; N] = std::array::from_fn(|i| {
            let t = 1.0 - i as f32 / (N - 1) as f32;
            c.alpha(t * t * (3.0 - 2.0 * t)).premul()
        });
        let (x0, y0, x1, y1) = self.clip(cast.grow(blur));
        let inner = r.grow(-radius.max(2.0));
        let (m0, m1) = Self::between(cast, radius, x0, x1);
        let (top, foot) = (cast.y + radius, cast.bottom() - radius);
        for y in y0..y1 {
            let cy = y as f32 + 0.5;
            let covered = cy > inner.y && cy < inner.bottom();
            let (s0, s1) = if covered {
                let s0 = ((r.x + 2.0).ceil() as i32).clamp(x0, x1);
                (s0, ((r.right() - 2.0).floor() as i32).clamp(s0, x1))
            } else {
                (x1, x1)
            };
            let row = self.row(y);
            let dark = |x: i32| {
                let d = cast.distance(radius, x as f32 + 0.5, cy);
                let t = (d + blur) / (2.0 * blur);
                if t < 1.0 {
                    table[(t.max(0.0) * (N - 1) as f32 + 0.5) as usize]
                } else {
                    0
                }
            };
            let mut one = |x: i32| {
                let src = dark(x);
                if src != 0 {
                    let p = &mut row[x as usize];
                    *p = over(*p, src);
                }
            };
            if !covered && m0 < m1 && (cy < top || cy > foot) {
                (x0..m0).chain(m1..x1).for_each(&mut one);
                let src = dark(m0);
                if src != 0 {
                    row[m0 as usize..m1 as usize].iter_mut().for_each(|p| *p = over(*p, src));
                }
            } else {
                (x0..s0).chain(s1..x1).for_each(&mut one);
            }
        }
    }

    /// Draw a picture scaled into `r`.
    pub fn image(&mut self, img: &Image, r: Rect, opacity: f32) {
        self.image_dim(img, r, opacity, 0.0);
    }

    /// The same, darkened by `dim`, where 1 is black.
    pub fn image_dim(&mut self, img: &Image, r: Rect, opacity: f32, dim: f32) {
        let light = ((1.0 - dim.clamp(0.0, 1.0)) * 256.0) as u32;
        if r.w < 1.0 || r.h < 1.0 || opacity <= 0.0 {
            return;
        }
        let k = (opacity.min(1.0) * 256.0) as u32;
        let level = img.level(r.w.max(r.h));
        let (x0, y0, x1, y1) = self.clip(r);
        let (sx, sy) = (level.w as f32 / r.w, level.h as f32 / r.h);
        // The same for every row: which pixels to blend, and how much of the column is ours.
        let columns: Vec<_> = (x0..x1)
            .map(|x| {
                let place = Level::place(((x as f32 + 0.5 - r.x) * sx - 0.5).max(0.0), level.w);
                (place, partial(x, r.x, r.right()))
            })
            .collect();
        for y in y0..y1 {
            // A row or column only partly inside `r` is drawn partly, so slow motion glides.
            let ky = partial(y, r.y, r.bottom());
            let (upper, lower, fy) = level.lines(((y as f32 + 0.5 - r.y) * sy - 0.5).max(0.0));
            let row = &mut self.row(y)[x0 as usize..x1 as usize];
            for (p, (place, kx)) in row.iter_mut().zip(&columns) {
                let s = Level::blend(upper, lower, *place, fy);
                if s >> 24 == 0 {
                    continue;
                }
                let s = if light == 256 { s } else { s & 0xff00_0000 | scale(s, light) & 0x00ff_ffff };
                let edge = ky * kx;
                let kk = if edge >= 1.0 { k } else { (k as f32 * edge) as u32 };
                *p = over(*p, if kk == 256 { s } else { scale(s, kk) });
            }
        }
    }

    /// Stamp a text mask in one colour with its top left corner at `x`, `y`.
    pub fn mask(&mut self, m: &Mask, x: f32, y: f32, c: Color) {
        let (ox, oy) = (x.round() as i32, y.round() as i32);
        let src = c.premul();
        let (x0, x1) = (ox.clamp(0, self.w), (ox + m.w).clamp(0, self.w));
        for y in oy.clamp(0, self.h)..(oy + m.h).clamp(0, self.h) {
            let line = &m.data[((y - oy) * m.w) as usize..][..m.w as usize];
            let row = self.row(y);
            for x in x0..x1 {
                let a = line[(x - ox) as usize] as u32;
                if a > 0 {
                    let p = &mut row[x as usize];
                    *p = over(*p, scale(src, a + (a >> 7)));
                }
            }
        }
    }

    /// A line with round ends.
    pub fn line(&mut self, a: (f32, f32), b: (f32, f32), width: f32, c: Color) {
        let r = width / 2.0;
        let bounds = Rect::new(a.0.min(b.0), a.1.min(b.1), (a.0 - b.0).abs(), (a.1 - b.1).abs());
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let len2 = (dx * dx + dy * dy).max(1e-6);
        self.shape(bounds.grow(r), c, |x, y| {
            let (px, py) = (x - a.0, y - a.1);
            let t = ((px * dx + py * dy) / len2).clamp(0.0, 1.0);
            (px - dx * t).hypot(py - dy * t) - r
        });
    }

    /// Part of a ring around `o`: `half` radians to either side of the direction `mid`.
    pub fn arc(&mut self, o: (f32, f32), r: f32, width: f32, mid: f32, half: f32, c: Color) {
        let (ms, mc) = mid.sin_cos();
        let (hs, hc) = half.sin_cos();
        let bounds = Rect::new(o.0 - r, o.1 - r, 2.0 * r, 2.0 * r).grow(width);
        self.shape(bounds, c, |x, y| {
            let (px, py) = (x - o.0, y - o.1);
            // Turned so that `mid` points along +x, and folded in half.
            let (u, v) = (px * mc + py * ms, (py * mc - px * ms).abs());
            let inside = v * hc <= u * hs || half >= std::f32::consts::PI;
            let d = if inside { (u.hypot(v) - r).abs() } else { (u - r * hc).hypot(v - r * hs) };
            d - width / 2.0
        });
    }

    pub fn circle(&mut self, o: (f32, f32), r: f32, c: Color) {
        let bounds = Rect::new(o.0 - r, o.1 - r, 2.0 * r, 2.0 * r);
        self.shape(bounds, c, |x, y| (x - o.0).hypot(y - o.1) - r);
    }

    /// Filled polygon with corners rounded by `round`; points clockwise, convex.
    pub fn convex(&mut self, pts: &[(f32, f32)], round: f32, c: Color) {
        let min = |f: fn(&(f32, f32)) -> f32| pts.iter().map(f).fold(f32::MAX, f32::min);
        let max = |f: fn(&(f32, f32)) -> f32| pts.iter().map(f).fold(f32::MIN, f32::max);
        let (x0, y0) = (min(|p| p.0), min(|p| p.1));
        let bounds = Rect::new(x0, y0, max(|p| p.0) - x0, max(|p| p.1) - y0);
        self.shape(bounds.grow(round), c, |x, y| {
            let (mut best, mut inside) = (f32::MAX, true);
            for i in 0..pts.len() {
                let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
                let (ex, ey, px, py) = (b.0 - a.0, b.1 - a.1, x - a.0, y - a.1);
                let t = ((px * ex + py * ey) / (ex * ex + ey * ey).max(1e-6)).clamp(0.0, 1.0);
                best = best.min((px - ex * t).hypot(py - ey * t));
                inside &= ex * py - ey * px >= 0.0;
            }
            if inside {
                -best - round
            } else {
                best - round
            }
        });
    }
}

/// Two waves, one behind the other.
pub fn logo(c: &mut Canvas, o: (f32, f32), size: f32, ink: Color) {
    for (dy, a) in [(-0.2, 1.0), (0.2, 0.55)] {
        let mid = o.1 + dy * size;
        let r = Rect::new(o.0 - size / 2.0, mid - size * 0.2, size, size * 0.4);
        c.shape(r, ink.alpha(a), |x, y| {
            let t = (x - o.0) / size;
            let phase = t * std::f32::consts::TAU * 1.25;
            let wave = mid - phase.sin() * size * 0.13;
            // Height above the curve, corrected for its slope to keep the line even.
            let slope = phase.cos() * 0.13 * std::f32::consts::TAU * 1.25;
            let line = (y - wave).abs() / (1.0 + slope * slope).sqrt() - size * 0.065;
            line.max((x - o.0).abs() - size / 2.0)
        });
    }
}

#[inline(always)]
fn partial(i: i32, lo: f32, hi: f32) -> f32 {
    ((i as f32 + 1.0).min(hi) - (i as f32).max(lo)).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paint(w: i32, h: i32, f: impl FnOnce(&mut Canvas)) -> Vec<u32> {
        let mut px = vec![0; (w * h) as usize];
        f(&mut Canvas::new(&mut px, w, h));
        px
    }

    /// A premultiplied pixel may never have more colour than opacity.
    fn valid(px: &[u32]) -> bool {
        px.iter().all(|p| {
            let a = p >> 24;
            (p >> 16 & 255) <= a && (p >> 8 & 255) <= a && (p & 255) <= a
        })
    }

    #[test]
    fn blending_is_exact_at_the_ends_and_never_overflows() {
        assert_eq!(over(0xff112233, 0), 0xff112233);
        assert_eq!(over(0xff112233, 0xff445566), 0xff445566);
        for a in 0..=255u8 {
            let s = Color { a, ..Color::WHITE }.premul();
            let r = over(0xffffffff, s);
            assert!(r >> 24 >= 254, "{a} {r:x}");
            assert!((r & 255) >= 254);
        }
    }

    #[test]
    fn a_rounded_rectangle_is_full_inside_and_empty_in_the_corner() {
        let px = paint(40, 30, |c| c.rrect(Rect::new(2.0, 2.0, 36.0, 26.0), 10.0, Color::WHITE));
        assert_eq!(px[15 * 40 + 20], 0xffffffff);
        assert_eq!(px[2 * 40 + 2], 0);
        assert_eq!(px[2 * 40 + 20], 0xffffffff);
        assert!(valid(&px));
    }

    #[test]
    fn the_fast_inside_agrees_with_the_distance_function() {
        let (r, rad) = (Rect::new(3.3, 4.7, 41.5, 22.2), 9.0);
        let fast = paint(50, 32, |c| c.rrect(r, rad, Color::WHITE));
        let slow = paint(50, 32, |c| c.shape(r, Color::WHITE, |x, y| r.distance(rad, x, y)));
        for (i, (a, b)) in fast.iter().zip(&slow).enumerate() {
            assert!((*a >> 24).abs_diff(*b >> 24) <= 1, "pixel {i}");
        }
    }

    #[test]
    fn lines_and_shadows_are_the_same_with_and_without_the_short_cut() {
        let same = |a: &[u32], b: &[u32]| {
            a.iter()
                .zip(b)
                .all(|(a, b)| (0..4).all(|i| (a >> (8 * i) & 255).abs_diff(b >> (8 * i) & 255) <= 1))
        };
        for (r, rad) in [(Rect::new(20.3, 18.6, 70.5, 30.2), 9.0), (Rect::new(20.0, 18.0, 70.0, 30.0), 15.0)]
        {
            let fast = paint(120, 80, |c| c.outline(r, rad, 1.5, Color::WHITE));
            let slow = paint(120, 80, |c| {
                c.shape(r, Color::WHITE, |x, y| (r.distance(rad, x, y) + 0.75).abs() - 0.75)
            });
            assert!(same(&fast, &slow));
            // A shadow of a wide shape, against one so far away that nothing is straight.
            let px = paint(120, 80, |c| c.shadow(r, rad, 12.0, 4.0, Color::BLACK));
            let cast = Rect { y: r.y + 4.0, ..r };
            for (x, y) in [(5, 5), (25, 14), (55, 10), (55, 16), (88, 60), (55, 58), (55, 64), (100, 35)] {
                let t = (cast.distance(rad, x as f32 + 0.5, y as f32 + 0.5) + 12.0) / 24.0;
                let t = 1.0 - ((t.clamp(0.0, 1.0) * 63.0 + 0.5) as i32 as f32 / 63.0);
                let want = Color::BLACK.alpha(t * t * (3.0 - 2.0 * t)).premul();
                assert_eq!(px[y * 120 + x], want, "{x} {y}");
            }
        }
    }

    #[test]
    fn drawing_outside_is_harmless() {
        let img = Image::new(8, 8, vec![0xffffffff; 64]);
        let back = Backdrop::plain(Color::BLACK);
        let mask = Mask { w: 5, h: 5, data: vec![255; 25] };
        for (x, y) in [(-500.0, -500.0), (-5.0, 4.0), (9.0, 9.0), (1e6, 1e6), (f32::NAN, 0.0)] {
            let r = Rect::new(x, y, 12.0, 12.0);
            let px = paint(10, 10, |c| {
                c.shadow(r, 4.0, 6.0, 2.0, Color::BLACK);
                c.glass(r, 4.0, &back.strip(-9999, 9999, 10, 10));
                c.outline(r, 4.0, 1.0, Color::WHITE);
                c.image(&img, r, 0.5);
                c.mask(&mask, x, y, Color::WHITE);
                c.line((x, y), (3.0, 3.0), 2.0, Color::WHITE);
                c.arc((x, y), 5.0, 2.0, 0.0, 1.0, Color::WHITE);
            });
            assert!(valid(&px));
        }
        paint(0, 0, |c| c.rrect(Rect::new(0.0, 0.0, 5.0, 5.0), 1.0, Color::WHITE));
    }

    #[test]
    fn text_can_be_read_on_any_wallpaper() {
        for hex in [0xffffff, 0, 0xffee00, 0x0000ff, 0x808080, 0xff0000] {
            assert!(Color::rgb(hex).at_most(92.0).luma() <= 94.0);
            assert!(Color::rgb(hex).at_least(188.0).luma() >= 186.0);
        }
    }

    #[test]
    fn a_shadow_fades_outwards() {
        let r = Rect::new(20.0, 20.0, 40.0, 20.0);
        let px = paint(80, 60, |c| c.shadow(r, 5.0, 12.0, 0.0, Color::BLACK));
        let a = |x: usize| px[30 * 80 + x] >> 24;
        assert!(a(18) > a(14) && a(14) > a(9) && a(5) == 0);
    }

    #[test]
    fn a_picture_keeps_its_colour_when_scaled() {
        let img = Image::new(64, 64, vec![0xff204060; 64 * 64]);
        let px = paint(32, 32, |c| c.image(&img, Rect::new(1.0, 1.0, 30.0, 30.0), 1.0));
        let p = px[16 * 32 + 16];
        assert!((p >> 16 & 255).abs_diff(0x20) < 3 && (p & 255).abs_diff(0x60) < 3);
        assert_eq!(px[0], 0);
    }
}
