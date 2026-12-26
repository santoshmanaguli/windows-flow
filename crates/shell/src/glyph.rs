//! The symbols of the bar, the control centre and search. All drawn for Windows Flow.

use crate::worker::Net;
use flow_paint::{Canvas, Color, Rect};
use std::f32::consts::{FRAC_PI_2, PI};

type P = (f32, f32);

fn around(o: P, w: f32, h: f32) -> Rect {
    Rect::new(o.0 - w / 2.0, o.1 - h / 2.0, w, h)
}

pub fn lens(c: &mut Canvas, o: P, f: f32, ink: Color) {
    let q = (o.0 - 1.3 * f, o.1 - 1.3 * f);
    c.arc(q, 4.5 * f, 1.4 * f, 0.0, PI, ink);
    c.line((q.0 + 3.6 * f, q.1 + 3.6 * f), (q.0 + 6.9 * f, q.1 + 6.9 * f), 1.6 * f, ink);
}

/// Two switches, one off and one on.
pub fn switches(c: &mut Canvas, o: P, f: f32, ink: Color) {
    let top = around((o.0, o.1 - 3.4 * f), 13.0 * f, 5.6 * f);
    let low = around((o.0, o.1 + 3.4 * f), 13.0 * f, 5.6 * f);
    c.outline(top, 2.8 * f, 1.2 * f, ink);
    c.circle((top.right() - 2.8 * f, top.y + 2.8 * f), 1.7 * f, ink);
    // The knob is cut out of the filled switch.
    let knob = (low.x + 2.8 * f, low.y + 2.8 * f);
    c.shape(low, ink, |x, y| {
        let r = low.h / 2.0;
        let dx = (x - low.x - low.w / 2.0).abs() - low.w / 2.0 + r;
        let body = dx.max(0.0).hypot(y - low.y - r) - r;
        body.max(1.6 * f - (x - knob.0).hypot(y - knob.1))
    });
}

pub fn speaker(c: &mut Canvas, o: P, f: f32, waves: usize, muted: bool, ink: Color) {
    let x = o.0 - if waves > 0 || muted { 4.4 * f } else { 0.0 };
    c.rrect(Rect::new(x - 3.6 * f, o.1 - 2.1 * f, 3.6 * f, 4.2 * f), 0.8 * f, ink);
    let cone = [
        (x - 1.8 * f, o.1 - 1.6 * f),
        (x + 1.6 * f, o.1 - 4.2 * f),
        (x + 1.6 * f, o.1 + 4.2 * f),
        (x - 1.8 * f, o.1 + 1.6 * f),
    ];
    c.convex(&cone, 0.5 * f, ink);
    if muted {
        let (q, m) = (2.2 * f, (x + 7.0 * f, o.1));
        c.line((m.0 - q, m.1 - q), (m.0 + q, m.1 + q), 1.4 * f, ink);
        c.line((m.0 - q, m.1 + q), (m.0 + q, m.1 - q), 1.4 * f, ink);
        return;
    }
    for i in 0..waves {
        c.arc((x + 1.4 * f, o.1), (3.5 + 2.6 * i as f32) * f, 1.35 * f, 0.0, 0.72, ink);
    }
}

pub fn net(c: &mut Canvas, o: P, f: f32, net: Net, ink: Color) {
    if net == Net::Cable {
        c.outline(around((o.0, o.1 - 1.0 * f), 12.0 * f, 8.0 * f), 1.8 * f, 1.4 * f, ink);
        c.line((o.0, o.1 + 3.0 * f), (o.0, o.1 + 5.0 * f), 1.4 * f, ink);
        c.line((o.0 - 3.2 * f, o.1 + 5.2 * f), (o.0 + 3.2 * f, o.1 + 5.2 * f), 1.4 * f, ink);
        return;
    }
    let foot = (o.0, o.1 + 4.6 * f);
    let bars = if let Net::Wifi(b) = net { b } else { 0 };
    let on = |need| ink.alpha(if bars >= need { 1.0 } else { 0.32 });
    c.circle(foot, 1.6 * f, on(1));
    c.arc(foot, 5.0 * f, 2.0 * f, -FRAC_PI_2, 0.70, on(2));
    c.arc(foot, 9.0 * f, 2.0 * f, -FRAC_PI_2, 0.74, on(4));
    if net == Net::None {
        c.line((o.0 - 5.0 * f, o.1 - 5.0 * f), (o.0 + 5.0 * f, o.1 + 5.0 * f), 1.4 * f, ink);
    }
}

/// A solid pill, filled as far as the charge goes.
pub fn battery(c: &mut Canvas, o: P, f: f32, level: u8, charging: bool, ink: Color) {
    let r = around((o.0 - 1.0 * f, o.1), 23.0 * f, 11.6 * f);
    c.rrect(r, 3.8 * f, ink.alpha(0.36));
    c.rrect(Rect::new(r.right() + 1.0 * f, o.1 - 2.0 * f, 1.4 * f, 4.0 * f), 0.7 * f, ink.alpha(0.36));
    let fill = match level {
        _ if charging => Color::rgb(0x34c759),
        0..=20 => Color::rgb(0xff453a),
        _ => ink,
    };
    let edge = r.x + r.w * level as f32 / 100.0;
    c.shape(r, fill, |x, y| {
        let q = 3.8 * f;
        let dx = (x - r.x - r.w / 2.0).abs() - r.w / 2.0 + q;
        let dy = (y - r.y - r.h / 2.0).abs() - r.h / 2.0 + q;
        (dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - q).max(x - edge)
    });
    if charging {
        let edge = [(0.8, -5.2), (-2.9, 0.8), (-0.3, 0.8), (-0.8, 5.2), (2.9, -0.8), (0.3, -0.8)];
        let m = (r.x + r.w / 2.0, o.1);
        let p = |i: usize| (m.0 + edge[i].0 * f, m.1 + edge[i].1 * f);
        c.convex(&[p(0), p(5), p(2), p(1)], 0.0, Color::WHITE);
        c.convex(&[p(5), p(4), p(3), p(2)], 0.0, Color::WHITE);
    }
}

pub fn bluetooth(c: &mut Canvas, o: P, f: f32, ink: Color) {
    let at = |x: f32, y: f32| (o.0 + x * f, o.1 + y * f);
    let path = [(-3.8, 3.6), (3.8, -3.6), (0.0, -7.2), (0.0, 7.2), (3.8, 3.6), (-3.8, -3.6)];
    for p in path.windows(2) {
        c.line(at(p[0].0, p[0].1), at(p[1].0, p[1].1), 1.5 * f, ink);
    }
}

pub fn moon(c: &mut Canvas, o: P, f: f32, ink: Color) {
    let r = 7.0 * f;
    c.shape(around(o, 2.0 * r, 2.0 * r), ink, |x, y| {
        let out = (x - o.0).hypot(y - o.1) - r;
        out.max(r * 0.86 - (x - o.0 - r * 0.52).hypot(y - o.1 + r * 0.42))
    });
}

/// A disc, half of it filled.
pub fn contrast(c: &mut Canvas, o: P, f: f32, ink: Color) {
    let r = 7.0 * f;
    c.arc(o, r, 1.6 * f, 0.0, PI, ink);
    c.shape(around(o, 2.0 * r, 2.0 * r), ink, |x, y| ((x - o.0).hypot(y - o.1) - r).max(o.0 - x));
}

pub fn sun(c: &mut Canvas, o: P, f: f32, big: bool, ink: Color) {
    let (r, a, b) = if big { (2.9, 5.0, 6.6) } else { (2.1, 4.0, 4.9) };
    c.circle(o, r * f, ink);
    for i in 0..8 {
        let (s, k) = (i as f32 * PI / 4.0).sin_cos();
        c.line((o.0 + k * a * f, o.1 + s * a * f), (o.0 + k * b * f, o.1 + s * b * f), 1.3 * f, ink);
    }
}

/// A screen with the dock on it.
pub fn dock(c: &mut Canvas, o: P, f: f32, ink: Color) {
    c.outline(around(o, 19.0 * f, 14.0 * f), 3.2 * f, 1.6 * f, ink);
    c.rrect(around((o.0, o.1 + 3.4 * f), 10.0 * f, 2.8 * f), 1.3 * f, ink);
}

/// A screen with a taskbar along its foot.
pub fn taskbar(c: &mut Canvas, o: P, f: f32, ink: Color) {
    c.outline(around(o, 19.0 * f, 14.0 * f), 3.2 * f, 1.6 * f, ink);
    c.line((o.0 - 8.0 * f, o.1 + 2.6 * f), (o.0 + 8.0 * f, o.1 + 2.6 * f), 1.6 * f, ink);
    c.circle((o.0 - 5.4 * f, o.1 + 4.8 * f), 0.8 * f, ink);
}

/// A screen and the wedge that sends it elsewhere.
pub fn cast(c: &mut Canvas, o: P, f: f32, ink: Color) {
    let r = around((o.0, o.1 - 1.0 * f), 18.0 * f, 12.0 * f);
    c.outline(r, 2.8 * f, 1.6 * f, ink);
    let wedge = [(o.0, o.1 + 1.6 * f), (o.0 + 5.0 * f, o.1 + 7.6 * f), (o.0 - 5.0 * f, o.1 + 7.6 * f)];
    c.convex(&wedge, 0.5 * f, ink);
}

pub fn calculator(c: &mut Canvas, o: P, f: f32, ink: Color) {
    c.outline(around(o, 13.0 * f, 18.0 * f), 3.0 * f, 1.6 * f, ink);
    c.rrect(around((o.0, o.1 - 4.8 * f), 7.6 * f, 3.0 * f), 0.8 * f, ink);
    for y in 0..3 {
        for x in 0..3 {
            c.circle((o.0 + (x as f32 - 1.0) * 3.1 * f, o.1 + (y as f32 * 3.0 - 0.4) * f), 1.0 * f, ink);
        }
    }
}

pub fn timer(c: &mut Canvas, o: P, f: f32, ink: Color) {
    c.arc(o, 7.6 * f, 1.6 * f, 0.55, 2.55, ink);
    c.line(o, (o.0 - 3.6 * f, o.1 - 3.6 * f), 1.8 * f, ink);
}

/// Four corners of a frame around a dot.
pub fn capture(c: &mut Canvas, o: P, f: f32, ink: Color) {
    let (a, b) = (8.0 * f, 4.2 * f);
    for (sx, sy) in [(1.0, 1.0), (1.0, -1.0), (-1.0, 1.0), (-1.0, -1.0)] {
        c.line((o.0 + sx * a, o.1 + sy * a), (o.0 + sx * b, o.1 + sy * a), 1.6 * f, ink);
        c.line((o.0 + sx * a, o.1 + sy * a), (o.0 + sx * a, o.1 + sy * b), 1.6 * f, ink);
    }
    c.arc(o, 3.4 * f, 1.6 * f, 0.0, PI, ink);
}

/// Play or pause (`turn` 0), or skip back (-1) or on (1).
pub fn transport(c: &mut Canvas, o: P, f: f32, turn: i32, playing: bool, ink: Color) {
    if turn == 0 && playing {
        for s in [-1.0, 1.0] {
            c.rrect(around((o.0 + s * 3.4 * f, o.1), 3.8 * f, 13.0 * f), 1.2 * f, ink);
        }
        return;
    }
    let mut wedge = |x: f32, w: f32, h: f32, s: f32| {
        let mut p =
            [(x - s * w / 2.0, o.1 - h / 2.0), (x + s * w / 2.0, o.1), (x - s * w / 2.0, o.1 + h / 2.0)];
        if s < 0.0 {
            p.reverse();
        }
        c.convex(&p, 0.7 * f, ink);
    };
    if turn == 0 {
        return wedge(o.0 + 0.8 * f, 10.0 * f, 13.0 * f, 1.0);
    }
    let s = turn as f32;
    wedge(o.0 - 3.6 * f, 6.2 * f, 8.6 * f, s);
    wedge(o.0 + 3.6 * f, 6.2 * f, 8.6 * f, s);
}

pub fn note(c: &mut Canvas, o: P, f: f32, ink: Color) {
    c.circle((o.0 - 4.0 * f, o.1 + 5.0 * f), 2.6 * f, ink);
    c.circle((o.0 + 4.4 * f, o.1 + 3.4 * f), 2.6 * f, ink);
    c.line((o.0 - 2.1 * f, o.1 + 5.0 * f), (o.0 - 2.1 * f, o.1 - 5.2 * f), 1.5 * f, ink);
    c.line((o.0 + 6.3 * f, o.1 + 3.4 * f), (o.0 + 6.3 * f, o.1 - 6.8 * f), 1.5 * f, ink);
    c.line((o.0 - 2.1 * f, o.1 - 4.6 * f), (o.0 + 6.3 * f, o.1 - 6.2 * f), 2.8 * f, ink);
}

/// Four tiles: all apps.
pub fn apps(c: &mut Canvas, o: P, f: f32, ink: Color) {
    for (x, y) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
        c.outline(around((o.0 + x * 4.3 * f, o.1 + y * 4.3 * f), 7.2 * f, 7.2 * f), 2.2 * f, 1.5 * f, ink);
    }
}

pub fn folder(c: &mut Canvas, o: P, f: f32, ink: Color) {
    c.outline(around((o.0, o.1 + 0.8 * f), 18.0 * f, 13.0 * f), 2.6 * f, 1.5 * f, ink);
    c.line((o.0 - 7.0 * f, o.1 - 7.0 * f), (o.0 - 2.4 * f, o.1 - 7.0 * f), 1.5 * f, ink);
    c.line((o.0 - 8.2 * f, o.1 - 2.2 * f), (o.0 + 8.2 * f, o.1 - 2.2 * f), 1.5 * f, ink);
}

/// Two sheets, one behind the other.
pub fn sheets(c: &mut Canvas, o: P, f: f32, ink: Color) {
    c.outline(around((o.0 - 2.0 * f, o.1 + 1.8 * f), 10.6 * f, 13.4 * f), 2.4 * f, 1.5 * f, ink);
    c.line((o.0 + 1.0 * f, o.1 - 7.8 * f), (o.0 + 5.4 * f, o.1 - 7.8 * f), 1.5 * f, ink);
    c.line((o.0 + 7.2 * f, o.1 - 6.0 * f), (o.0 + 7.2 * f, o.1 + 3.2 * f), 1.5 * f, ink);
    c.line((o.0 - 1.6 * f, o.1 - 7.8 * f), (o.0 + 5.8 * f, o.1 - 7.8 * f), 1.5 * f, ink);
    c.line((o.0 + 5.8 * f, o.1 - 7.8 * f), (o.0 + 7.2 * f, o.1 - 6.0 * f), 1.5 * f, ink);
}

pub fn lock(c: &mut Canvas, o: P, f: f32, ink: Color) {
    c.rrect(around((o.0, o.1 + 1.9 * f), 8.0 * f, 6.2 * f), 1.4 * f, ink);
    c.arc((o.0, o.1 - 1.4 * f), 2.5 * f, 1.3 * f, -FRAC_PI_2, FRAC_PI_2, ink);
}
