//! A window flowing into its icon at the foot of the screen, and out again.
//!
//! The window is cut into rows. First its sides bend into a funnel that ends at the icon
//! while its foot stretches down to it, then everything slides down inside the funnel.

/// Left, top, right, bottom.
pub type Area = [f32; 4];

/// One row of the window: which part of the picture (0 top, 1 foot) goes where.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Row {
    pub from: (f32, f32),
    pub to: Area,
}

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Slow start, slow end.
fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// How many rows to use next time, from how it went: `work` is the milliseconds one frame
/// kept us busy, `late` the share of frames that came too late. One row means the whole
/// window shrinks in one piece, which every computer can do.
pub fn next_count(now: usize, work: f32, late: f32) -> usize {
    // A quarter of a frame is ours. The compositor needs more for them than we do, and says
    // so by being late.
    let fits = now as f32 * (4.0 / work.max(0.1)).clamp(0.5, 1.4);
    let next = if late > 0.25 {
        fits.min((now as f32 * 0.6).max(ENOUGH as f32))
    } else if late > 0.08 {
        fits.min(now as f32)
    } else {
        fits
    } as usize;
    // Fewer look like stairs, so then none at all; but only where even they cost too much.
    if next >= ENOUGH {
        next.min(MOST)
    } else if work / now.max(1) as f32 * ENOUGH as f32 > 9.0 {
        1
    } else {
        ENOUGH
    }
}

/// With so many it is still a funnel. Late frames alone never lead below this: a laptop of
/// 2020 with Intel graphics shows 18 rows at every refresh, and 28 at every other one.
pub const ENOUGH: usize = 18;
/// The count to begin with on a computer we do not know, and the highest.
pub const FIRST: usize = 40;
pub const MOST: usize = 140;

/// The outline of the window at time `t`, for a graphics card that can bend one picture:
/// `count` + 1 lines from top to foot, each with its height, left and right end.
pub fn outline(window: Area, icon: Area, t: f32, count: usize) -> Vec<[f32; 3]> {
    let bend = ease(t / 0.5);
    let slide = ease((t - 0.2) / 0.8);
    let (top, foot) = (mix(window[1], icon[1], slide), mix(window[3], icon[3], bend));
    let deep = (icon[1] - window[1]).max(1.0);
    (0..=count)
        .map(|i| {
            let y = mix(top, foot, i as f32 / count.max(1) as f32);
            let side = ease((y - window[1]) / deep) * bend;
            [y, mix(window[0], icon[0], side), mix(window[2], icon[2], side)]
        })
        .collect()
}

/// The rows at time `t`: 0 is the window as it stands, 1 is all of it inside the icon.
pub fn rows(window: Area, icon: Area, t: f32, count: usize) -> Vec<Row> {
    if count <= 1 {
        let to = std::array::from_fn(|i| mix(window[i], icon[i], ease(t)).round());
        return vec![Row { from: (0.0, 1.0), to }];
    }
    let bend = ease(t / 0.5);
    let slide = ease((t - 0.2) / 0.8);
    let (top, foot) = (mix(window[1], icon[1], slide), mix(window[3], icon[3], bend));
    let deep = (icon[1] - window[1]).max(1.0);
    // How far the sides have come to the icon at height `y`.
    let side = |y: f32| ease((y - window[1]) / deep) * bend;

    // Thin rows where the sides run flat, for there the steps between rows show most.
    const FINE: usize = 96;
    let wide = (window[0] - icon[0]).abs().max((window[2] - icon[2]).abs());
    let weight = |v: f32| {
        let y = mix(top, foot, v);
        (y - top) * 0.6 + (side(y) - side(top)) * wide
    };
    let all: Vec<f32> = (0..=FINE).map(|i| weight(i as f32 / FINE as f32)).collect();
    let mut at = 0;
    let mut cut = |i: usize| {
        if i == 0 || i == count {
            return (i / count) as f32;
        }
        let want = all[FINE] * i as f32 / count as f32;
        while at + 1 < FINE && all[at + 1] < want {
            at += 1;
        }
        let part = (want - all[at]) / (all[at + 1] - all[at]).max(1e-6);
        ((at as f32 + part.clamp(0.0, 1.0)) / FINE as f32).clamp(0.0, 1.0)
    };
    let cuts: Vec<f32> = (0..=count).map(&mut cut).collect();
    cuts.windows(2)
        .map(|c| {
            // Whole pixels, shared by neighbours, so that no gap opens between rows.
            let (y0, y1) = (mix(top, foot, c[0]).round(), mix(top, foot, c[1]).round());
            let s = side((y0 + y1) / 2.0);
            let (l, r) = (mix(window[0], icon[0], s), mix(window[2], icon[2], s));
            Row { from: (c[0], c[1]), to: [l.round(), y0, r.round(), y1] }
        })
        .collect()
}

/// A window on its way from one place to another, as when it is maximised.
pub fn between(a: Area, b: Area, t: f32) -> Area {
    // Off quickly, and a soft landing.
    let t = 1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(4);
    std::array::from_fn(|i| mix(a[i], b[i], t).round())
}

/// It goes out only when it is nearly inside the icon.
pub fn opacity(t: f32) -> f32 {
    1.0 - ease((t - 0.82) / 0.18)
}

#[cfg(test)]
mod tests {
    use super::*;

    const WINDOW: Area = [200.0, 100.0, 1000.0, 700.0];
    const ICON: Area = [1200.0, 1000.0, 1248.0, 1048.0];

    #[test]
    fn starts_as_the_window_and_ends_as_the_icon() {
        for (t, want) in [(0.0, WINDOW), (1.0, ICON)] {
            let all: Vec<Row> = rows(WINDOW, ICON, t, 40);
            assert_eq!((all[0].to[1], all[39].to[3]), (want[1], want[3]));
            assert!(all.iter().all(|r| (r.to[0], r.to[2]) == (want[0], want[2])), "{t}");
        }
        assert_eq!((opacity(0.0), opacity(0.8), opacity(1.0)), (1.0, 1.0, 0.0));
    }

    #[test]
    fn has_no_gaps_and_never_leaves_the_space_between() {
        // Also for a window that reaches below the icon, as in full screen.
        for window in [WINDOW, [0.0, 0.0, 1920.0, 1080.0]] {
            for step in 0..=100 {
                let mut last: Option<Row> = None;
                for r in rows(window, ICON, step as f32 / 100.0, 64) {
                    let [l, t, r2, b] = r.to;
                    assert!(l < r2 && t <= b && l >= window[0] && r2 <= ICON[2].max(window[2]));
                    assert!(t >= window[1] && b <= ICON[3].max(window[3]));
                    if let Some(p) = last {
                        assert_eq!((p.to[3], p.from.1), (t, r.from.0));
                    }
                    last = Some(r);
                }
            }
        }
    }

    #[test]
    fn one_row_is_the_whole_window_shrinking() {
        let at = |t| rows(WINDOW, ICON, t, 1)[0];
        assert_eq!((at(0.0).to, at(1.0).to, at(0.4).from), (WINDOW, ICON, (0.0, 1.0)));
    }

    #[test]
    fn the_count_fits_the_computer() {
        // `cost` is the time one row takes.
        let after = |cost: f32, late| (0..20).fold(FIRST, |n, _| next_count(n, cost * n as f32, late));
        assert_eq!(after(0.01, 0.0), MOST);
        assert!((50..=60).contains(&after(0.07, 0.0)), "{}", after(0.07, 0.0));
        // The compositor is what is slow.
        assert_eq!((after(0.01, 0.7), after(0.01, 0.1)), (ENOUGH, FIRST));
        assert_eq!(after(1.0, 0.0), 1);
        // From one row there is a way back.
        assert_eq!(next_count(1, 0.1, 0.5), ENOUGH);
        // One bad moment does not cost the effect.
        assert!(next_count(FIRST, 6.0, 1.0) > 12);
    }

    #[test]
    fn only_goes_down() {
        let top = |t| rows(WINDOW, ICON, t, 10)[0].to[1];
        assert!((1..=50).all(|i| top(i as f32 / 50.0) >= top((i - 1) as f32 / 50.0)));
    }

    #[test]
    fn the_outline_goes_from_the_window_into_the_icon() {
        let (w, i) = ([100.0, 50.0, 900.0, 650.0], [400.0, 700.0, 460.0, 760.0]);
        let ends = |t| {
            let o = outline(w, i, t, 160);
            (o[0], o[160])
        };
        assert_eq!(ends(0.0), ([50.0, 100.0, 900.0], [650.0, 100.0, 900.0]));
        let (a, b) = ends(1.0);
        assert!((a[0] - 700.0).abs() < 0.5 && (b[0] - 760.0).abs() < 0.5);
        assert!((b[1] - 400.0).abs() < 0.5 && (b[2] - 460.0).abs() < 0.5);
        // Never wider further down, which would look torn.
        for t in 0..=20 {
            let o = outline(w, i, t as f32 / 20.0, 160);
            assert!(o.windows(2).all(|p| p[1][2] - p[1][1] <= p[0][2] - p[0][1] + 0.01));
        }
    }
}
