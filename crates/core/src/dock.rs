//! Where every dock icon goes, magnified around the pointer.
//!
//! The dock at rest is a line of slots. Magnification stretches that line around the
//! pointer `m`: a point at `p` moves by the integral of the extra size between `m` and
//! `p`. Because it is one continuous function, icons can never overlap or jitter, and
//! the point under the pointer stays where it is.

use std::f32::consts::PI;

#[derive(Clone, Copy, Debug)]
pub struct Wave {
    /// Pointer position along the dock.
    pub at: f32,
    /// Distance from the pointer at which icons are back to their normal size.
    pub reach: f32,
    /// How much bigger an icon right under the pointer gets; 0.0 is no change.
    pub extra: f32,
}

impl Wave {
    pub const FLAT: Wave = Wave { at: 0.0, reach: 1.0, extra: 0.0 };

    /// Map a position on the resting dock to the magnified dock.
    pub fn map(&self, p: f32) -> f32 {
        let d = (p - self.at).clamp(-self.reach, self.reach);
        // Integral of (1 + cos(pi d / reach)) / 2.
        let area = d / 2.0 + self.reach / (2.0 * PI) * (PI * d / self.reach).sin();
        p + self.extra * area
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slot {
    pub left: f32,
    pub right: f32,
}

impl Slot {
    pub fn width(&self) -> f32 {
        self.right - self.left
    }
    pub fn center(&self) -> f32 {
        (self.left + self.right) / 2.0
    }
}

/// Lay out slots of the given resting widths, centred on `center`.
pub fn layout(widths: &[f32], center: f32, wave: Wave) -> Vec<Slot> {
    let mut x = center - widths.iter().sum::<f32>() / 2.0;
    widths
        .iter()
        .map(|w| {
            let slot = Slot { left: wave.map(x), right: wave.map(x + w) };
            x += w;
            slot
        })
        .collect()
}

/// The slot under `x`, if any.
pub fn hit(slots: &[Slot], x: f32) -> Option<usize> {
    slots.iter().position(|s| x >= s.left && x < s.right)
}

/// Largest icon size, at most `wanted`, that lets the magnified dock fit `room`.
pub fn fit(wanted: f32, count: usize, room: f32, extra: f32, reach_slots: f32) -> f32 {
    let slots = count as f32 + extra * reach_slots + 1.5;
    wanted.min(room / slots).max(16.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: [f32; 6] = [50.0; 6];

    fn wave(at: f32) -> Wave {
        Wave { at, reach: 120.0, extra: 0.8 }
    }

    #[test]
    fn at_rest_slots_are_even_and_centred() {
        let s = layout(&W, 500.0, Wave::FLAT);
        assert_eq!(s[0].left, 350.0);
        assert_eq!(s[5].right, 650.0);
    }

    #[test]
    fn neighbours_always_touch_and_never_overlap() {
        for i in 0..400 {
            let s = layout(&W, 500.0, wave(300.0 + i as f32));
            for p in s.windows(2) {
                assert!((p[0].right - p[1].left).abs() < 1e-3);
                assert!(p[0].width() >= 49.9);
            }
        }
    }

    #[test]
    fn the_point_under_the_pointer_does_not_move() {
        for at in [351.0, 430.0, 500.0, 649.0] {
            assert!((wave(at).map(at) - at).abs() < 1e-3);
        }
    }

    #[test]
    fn the_icon_under_the_pointer_is_the_biggest() {
        let s = layout(&W, 500.0, wave(475.0));
        let big = (0..6).max_by(|&a, &b| s[a].width().total_cmp(&s[b].width()));
        assert_eq!(big, hit(&s, 475.0));
    }

    #[test]
    fn a_crowded_dock_shrinks_to_fit() {
        let size = fit(56.0, 40, 1200.0, 0.8, 2.4);
        assert!(size < 56.0 && size * 40.0 < 1200.0);
        assert_eq!(fit(56.0, 8, 1200.0, 0.8, 2.4), 56.0);
    }

    #[test]
    fn an_empty_dock_is_fine() {
        assert!(layout(&[], 10.0, wave(3.0)).is_empty());
        assert_eq!(hit(&[], 3.0), None);
    }
}
