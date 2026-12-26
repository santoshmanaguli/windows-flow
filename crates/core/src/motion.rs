//! Springs solved in closed form.
//!
//! The usual approach (add velocity, add position, every frame) changes with the
//! frame rate: 60 Hz and 144 Hz screens move differently, and one slow frame makes
//! the motion jump. Here each step is the exact solution of the spring equation for
//! the time that really passed, so the path is the same at any frame rate.

#[derive(Clone, Copy, Debug)]
pub struct Spring {
    pub value: f32,
    pub target: f32,
    velocity: f32,
    /// Undamped angular frequency, 1/s. Higher is faster.
    omega: f32,
    /// 1.0 settles without overshoot, below 1.0 bounces.
    damping: f32,
}

impl Spring {
    /// `response` is roughly the time in seconds the spring takes to arrive.
    pub fn new(value: f32, response: f32, damping: f32) -> Self {
        Self {
            value,
            target: value,
            velocity: 0.0,
            omega: std::f32::consts::TAU / response.max(0.01),
            damping: damping.clamp(0.1, 1.0),
        }
    }

    /// Jump to `v` without moving.
    pub fn snap(&mut self, v: f32) {
        self.value = v;
        self.target = v;
        self.velocity = 0.0;
    }

    /// Advance by `dt` seconds. Returns true while still moving.
    pub fn step(&mut self, dt: f32) -> bool {
        if self.at_rest() {
            self.snap(self.target);
            return false;
        }
        let (w, z) = (self.omega, self.damping);
        let x0 = self.value - self.target;
        let v0 = self.velocity;
        let decay = (-z * w * dt).exp();
        let (x, v) = if z >= 0.999 {
            let c = v0 + w * x0;
            ((x0 + c * dt) * decay, (v0 - w * c * dt) * decay)
        } else {
            let wd = w * (1.0 - z * z).sqrt();
            let b = (v0 + z * w * x0) / wd;
            let (s, c) = (wd * dt).sin_cos();
            let x = decay * (x0 * c + b * s);
            (x, decay * (wd * (b * c - x0 * s)) - z * w * x)
        };
        self.value = self.target + x;
        self.velocity = v;
        if self.at_rest() {
            self.snap(self.target);
            return false;
        }
        true
    }

    pub fn at_rest(&self) -> bool {
        (self.value - self.target).abs() < 0.001 && self.velocity.abs() < 0.01
    }
}

/// Height (0..=1) of an icon `t` seconds into a series of hops, one every `period`.
pub fn hop(t: f32, period: f32) -> f32 {
    let p = (t / period).fract();
    4.0 * p * (1.0 - p)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn path_does_not_depend_on_frame_rate() {
        for damping in [1.0, 0.7] {
            let run = |hz: usize| {
                let mut s = Spring::new(0.0, 0.4, damping);
                s.target = 1.0;
                for _ in 0..hz / 10 {
                    s.step(1.0 / hz as f32);
                }
                s.value
            };
            assert!((run(60) - run(240)).abs() < 1e-3);
        }
    }

    #[test]
    fn settles_exactly_and_reports_rest() {
        let mut s = Spring::new(0.0, 0.3, 0.6);
        s.target = 1.0;
        let mut frames = 0;
        while s.step(1.0 / 60.0) {
            frames += 1;
            assert!(frames < 300, "never came to rest");
        }
        assert_eq!(s.value, 1.0);
    }

    #[test]
    fn a_long_stall_does_not_explode() {
        let mut s = Spring::new(0.0, 0.2, 0.5);
        s.target = 1.0;
        s.step(30.0);
        assert!((s.value - 1.0).abs() < 0.01);
    }

    #[test]
    fn can_be_redirected_midway_without_a_jump() {
        let mut s = Spring::new(0.0, 0.3, 1.0);
        s.target = 1.0;
        s.step(0.05);
        let before = s.value;
        s.target = 0.0;
        s.step(0.001);
        assert!((s.value - before).abs() < 0.05);
    }

    #[test]
    fn hops_start_and_end_on_the_ground() {
        assert_eq!(hop(0.0, 0.6), 0.0);
        assert!((hop(0.3, 0.6) - 1.0).abs() < 1e-5);
        assert!(hop(0.5999, 0.6) < 0.01);
    }
}
