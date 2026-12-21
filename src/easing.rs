//! Standard easing curves and timed tweens for deterministic glass UI animations.

/// Normalized easing curve mapping `t` in `0.0..=1.0` to `0.0..=1.0`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Easing {
    Linear,
    #[default]
    EaseOutCubic,
    EaseInOutCubic,
    EaseOutExpo,
    EaseOutQuint,
}

impl Easing {
    /// Evaluates the easing curve at normalized time `t` (clamped to `0.0..=1.0`).
    #[must_use]
    pub fn eval(self, t: f32) -> f32 {
        let t = if t.is_finite() {
            t.clamp(0.0, 1.0)
        } else {
            0.0
        };
        match self {
            Self::Linear => t,
            Self::EaseOutCubic => 1.0 - (1.0 - t).powi(3),
            Self::EaseInOutCubic => {
                if t < 0.5 {
                    4.0 * t * t * t
                } else {
                    1.0 - (-2.0 * t + 2.0).powi(3) * 0.5
                }
            }
            Self::EaseOutExpo => {
                if t >= 1.0 {
                    1.0
                } else {
                    1.0 - 2.0_f32.powf(-10.0 * t)
                }
            }
            Self::EaseOutQuint => 1.0 - (1.0 - t).powi(5),
        }
    }
}

/// Timed scalar tween with configurable [`Easing`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tween {
    from: f32,
    to: f32,
    duration: f32,
    elapsed: f32,
    easing: Easing,
}

impl Tween {
    /// Creates a tween from `from` to `to` over `duration_secs` seconds.
    #[must_use]
    pub fn new(from: f32, to: f32, duration_secs: f32, easing: Easing) -> Self {
        let from = if from.is_finite() { from } else { 0.0 };
        let to = if to.is_finite() { to } else { from };
        let duration = if duration_secs.is_finite() {
            duration_secs.max(0.001)
        } else {
            0.25
        };
        Self {
            from,
            to,
            duration,
            elapsed: 0.0,
            easing,
        }
    }

    /// Advances the tween by `dt_secs`. Returns `true` while still running.
    pub fn step(&mut self, dt_secs: f32) -> bool {
        if dt_secs.is_finite() && dt_secs > 0.0 {
            self.elapsed = (self.elapsed + dt_secs).min(self.duration);
        }
        self.elapsed < self.duration
    }

    /// Returns the current eased value.
    #[must_use]
    pub fn value(&self) -> f32 {
        let t = (self.elapsed / self.duration).clamp(0.0, 1.0);
        let e = self.easing.eval(t);
        self.from + (self.to - self.from) * e
    }

    /// Returns `true` once the tween has reached `to`.
    #[must_use]
    pub fn is_done(&self) -> bool {
        self.elapsed >= self.duration
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_easing_curves_map_endpoints_and_stay_monotonic() {
        for curve in [
            Easing::Linear,
            Easing::EaseOutCubic,
            Easing::EaseInOutCubic,
            Easing::EaseOutExpo,
            Easing::EaseOutQuint,
        ] {
            assert!((curve.eval(0.0) - 0.0).abs() < 1e-4);
            assert!((curve.eval(1.0) - 1.0).abs() < 1e-4);
            let mut prev = 0.0;
            for step in 1..=20 {
                let v = curve.eval(step as f32 / 20.0);
                assert!(v >= prev - 1e-5, "{curve:?} was not monotonic");
                prev = v;
            }
        }
    }

    #[test]
    fn tween_reaches_target_and_finishes() {
        let mut tw = Tween::new(10.0, 50.0, 0.2, Easing::EaseOutCubic);
        assert!(!tw.is_done());
        tw.step(0.1);
        assert!(tw.value() > 30.0 && tw.value() < 50.0);
        tw.step(0.2);
        assert!(tw.is_done());
        assert!((tw.value() - 50.0).abs() < 1e-4);
    }
}
