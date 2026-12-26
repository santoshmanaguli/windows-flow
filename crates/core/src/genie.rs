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
    let next = match () {
        _ if work > 5.0 || late > 0.35 => now / 3,
        _ if work > 2.5 || late > 0.12 => now * 2 / 3,
        _ if work < 1.2 && late < 0.04 => now + now / 4 + 1,
        _ => now,
    };
    // Fewer than this look like stairs.
    if next < 14 {
        1
    } else {
        next.min(MOST)
    }
}

/// The count to begin with on a computer we do not know, and the highest.
pub const FIRST: usize = 40;
pub const MOST: usize = 120;

/// The rows at time `t`: 0 is the window as it stands, 1 is all of it inside the icon.
pub fn rows(window: Area, icon: Area, t: f32, count: usize) -> impl Iterator<Item = Row> {
    let bend = ease(t / 0.5);
    let slide = ease((t - 0.2) / 0.8);
    let (top, foot) = (mix(window[1], icon[1], slide), mix(window[3], icon[3], bend));
    let deep = (icon[1] - window[1]).max(1.0);
    // How far the sides have come to the icon at height `y`.
    let side = move |y: f32| ease((y - window[1]) / deep) * bend;
    let n = count.max(1);
    let whole =
        Row { from: (0.0, 1.0), to: std::array::from_fn(|i| mix(window[i], icon[i], ease(t)).round()) };
    (0..n).map(move |i| {
        if n == 1 {
            return whole;
        }
        let (a, b) = (i as f32 / n as f32, (i + 1) as f32 / n as f32);
        // Whole pixels, shared by neighbours, so that no gap opens between rows.
        let (y0, y1) = (mix(top, foot, a).round(), mix(top, foot, b).round());
        let s = side((y0 + y1) / 2.0);
        let (l, r) = (mix(window[0], icon[0], s), mix(window[2], icon[2], s));
        Row { from: (a, b), to: [l.round(), y0, r.round(), y1] }
    })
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
            let all: Vec<Row> = rows(WINDOW, ICON, t, 40).collect();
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
        let at = |t| rows(WINDOW, ICON, t, 1).next().unwrap();
        assert_eq!((at(0.0).to, at(1.0).to, at(0.4).from), (WINDOW, ICON, (0.0, 1.0)));
    }

    #[test]
    fn the_count_fits_the_computer() {
        let after = |work, late| (0..12).fold(FIRST, |n, _| next_count(n, work, late));
        assert_eq!(
            (after(0.5, 0.0), after(2.0, 0.08), after(9.0, 0.0), after(0.5, 0.6)),
            (MOST, FIRST, 1, 1)
        );
    }

    #[test]
    fn only_goes_down() {
        let top = |t| rows(WINDOW, ICON, t, 10).next().unwrap().to[1];
        assert!((1..=50).all(|i| top(i as f32 / 50.0) >= top((i - 1) as f32 / 50.0)));
    }
}
