//! A window flowing into its icon at the foot of the screen, and out again.
//!
//! First its sides bend into a funnel that ends at the icon while its foot stretches down to
//! it, then everything slides down inside the funnel. Where the graphics card cannot bend a
//! picture, the window shrinks into the icon in one piece.

/// Left, top, right, bottom.
pub type Area = [f32; 4];

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Slow start, slow end.
fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The outline of the window at time `t`, for a graphics card that can bend one picture:
/// `count` + 1 lines from top to foot, each with its height, left and right end.
pub fn outline(window: Area, icon: Area, t: f32, count: usize) -> Vec<[f32; 3]> {
    // Measured on macOS 27, frame by frame: it leans over first, then the foot drops into the
    // dock, and only then the top follows.
    let bend = ease(t / 0.62);
    let drop = ease((t - 0.32) / 0.26);
    let slide = ease((t - 0.3) / 0.7);
    let (top, foot) = (mix(window[1], icon[1], slide), mix(window[3], icon[3], drop));
    let deep = (icon[1] - window[1]).max(1.0);
    (0..=count)
        .map(|i| {
            let y = mix(top, foot, i as f32 / count.max(1) as f32);
            let side = ease((y - window[1]) / deep) * bend;
            [y, mix(window[0], icon[0], side), mix(window[2], icon[2], side)]
        })
        .collect()
}

/// The window at time `t`, in one piece.
pub fn whole(window: Area, icon: Area, t: f32) -> Area {
    let icon = fit(window, icon);
    std::array::from_fn(|i| mix(window[i], icon[i], ease(t)).round())
}

/// A window on its way from one place to another, as when it is maximised.
pub fn between(a: Area, b: Area, t: f32) -> Area {
    // Off quickly, and a soft landing.
    let t = 1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(4);
    std::array::from_fn(|i| mix(a[i], b[i], t).round())
}

/// The way of several windows that go together, from `a` to `b`: off quickly, softly home.
pub fn together(a: f32, b: f32, t: f32) -> f32 {
    mix(a, b, 1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3))
}

/// The window made small enough for the icon, without squeezing it.
pub fn fit(window: Area, icon: Area) -> Area {
    let (w, h) = ((window[2] - window[0]).max(1.0), (window[3] - window[1]).max(1.0));
    let f = ((icon[2] - icon[0]) / w).min((icon[3] - icon[1]) / h);
    let (x, y) = ((icon[0] + icon[2]) / 2.0, (icon[1] + icon[3]) / 2.0);
    [x - w * f / 2.0, y - h * f / 2.0, x + w * f / 2.0, y + h * f / 2.0]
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
    fn in_one_piece_it_starts_as_the_window_and_ends_inside_the_icon() {
        let ends = fit(WINDOW, ICON).map(f32::round);
        assert_eq!((whole(WINDOW, ICON, 0.0), whole(WINDOW, ICON, 1.0)), (WINDOW, ends));
        assert_eq!((opacity(0.0), opacity(0.8), opacity(1.0)), (1.0, 1.0, 0.0));
    }

    #[test]
    fn several_fit_into_their_icons_and_can_turn_round() {
        let [l, t, r, b] = fit(WINDOW, ICON);
        assert!(l >= ICON[0] && t >= ICON[1] && r <= ICON[2] && b <= ICON[3]);
        assert!(((r - l) / (b - t) - 800.0 / 600.0).abs() < 0.01);
        // From the middle of the way back to the start, without a leap.
        assert_eq!((together(0.4, 0.0, 0.0), together(0.4, 0.0, 1.0)), (0.4, 0.0));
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
