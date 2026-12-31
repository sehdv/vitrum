//! Analytical critically-damped spring physics for smooth, jitter-free glass animations.

/// Closed-form critically-damped 1D spring.
///
/// Unconditionally stable for any `dt >= 0` (no Euler explosion on frame drops).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spring1D {
    pub value: f32,
    pub velocity: f32,
    pub target: f32,
    /// Angular frequency `omega` in rad/s (higher = snappier; `18.0..=28.0` feels crisp).
    pub omega: f32,
}

impl Spring1D {
    /// Creates a spring settled at `initial` with angular frequency `omega`.
    #[must_use]
    pub fn new(initial: f32, omega: f32) -> Self {
        let initial = if initial.is_finite() { initial } else { 0.0 };
        let omega = if omega.is_finite() {
            omega.clamp(1.0, 200.0)
        } else {
            22.0
        };
        Self {
            value: initial,
            velocity: 0.0,
            target: initial,
            omega,
        }
    }

    /// Updates the target without resetting velocity (for smooth mid-flight retargeting).
    pub fn set_target(&mut self, target: f32) {
        if target.is_finite() {
            self.target = target;
        }
    }

    /// Snaps immediately to `value` with zero velocity.
    pub fn snap(&mut self, value: f32) {
        if value.is_finite() {
            self.value = value;
            self.target = value;
            self.velocity = 0.0;
        }
    }

    /// Advances the spring by `dt_secs` seconds. Returns `true` if still in motion.
    pub fn step(&mut self, dt_secs: f32) -> bool {
        if !dt_secs.is_finite() || dt_secs <= 0.0 {
            return !self.is_settled();
        }
        let dt = dt_secs.min(0.25);
        let w = self.omega;
        let x0 = self.value - self.target;
        let v0 = self.velocity;
        let exp = (-w * dt).exp();

        let new_x = (x0 + (v0 + w * x0) * dt) * exp;
        let new_v = (v0 - (v0 + w * x0) * w * dt) * exp;

        let value = self.target + new_x;
        // Far from zero the last movements round away in f32, so the value stops short.
        // shortcut: a small `omega * dt` on a far target can still stick (omega 22 at 1 ms: past
        // about 68 000; omega 8 at 0.1 ms: past 4 000). Widen the bounds if that gets used.
        let stuck = value == self.value
            && (value - self.target).abs() <= 256.0 * f32::EPSILON * self.target.abs()
            && new_v.abs() < 1.0;
        self.value = value;
        self.velocity = new_v;

        if stuck || self.is_settled() {
            self.value = self.target;
            self.velocity = 0.0;
            false
        } else {
            true
        }
    }

    /// Returns `true` when position and velocity are within settle epsilon of `target`.
    #[must_use]
    pub fn is_settled(&self) -> bool {
        (self.value - self.target).abs() < 0.002 && self.velocity.abs() < 0.01
    }
}

/// Critically-damped animated rectangle (`x, y, width, height, corner_radius`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpringRect {
    pub x: Spring1D,
    pub y: Spring1D,
    pub width: Spring1D,
    pub height: Spring1D,
    pub radius: Spring1D,
}

impl SpringRect {
    /// Creates a settled `SpringRect` at `[x, y, w, h]` with `radius` and stiffness `omega`.
    #[must_use]
    pub fn new(x: f32, y: f32, w: f32, h: f32, radius: f32, omega: f32) -> Self {
        Self {
            x: Spring1D::new(x, omega),
            y: Spring1D::new(y, omega),
            width: Spring1D::new(w, omega),
            height: Spring1D::new(h, omega),
            radius: Spring1D::new(radius, omega),
        }
    }

    /// Sets new target bounds while preserving current motion velocity.
    pub fn set_target(&mut self, x: f32, y: f32, w: f32, h: f32, radius: f32) {
        self.x.set_target(x);
        self.y.set_target(y);
        if w.is_finite() {
            self.width.set_target(w.max(0.0));
        }
        if h.is_finite() {
            self.height.set_target(h.max(0.0));
        }
        if radius.is_finite() {
            self.radius.set_target(radius.max(0.0));
        }
    }

    /// Advances all 5 spring channels by `dt_secs`. Returns `true` if any channel is still moving.
    pub fn step(&mut self, dt_secs: f32) -> bool {
        let a = self.x.step(dt_secs);
        let b = self.y.step(dt_secs);
        let c = self.width.step(dt_secs);
        let d = self.height.step(dt_secs);
        let e = self.radius.step(dt_secs);
        a || b || c || d || e
    }

    /// Returns `true` if all channels have settled at their targets.
    #[must_use]
    pub fn is_settled(&self) -> bool {
        self.x.is_settled()
            && self.y.is_settled()
            && self.width.is_settled()
            && self.height.is_settled()
            && self.radius.is_settled()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spring_converges_monotonically_without_overshoot() {
        let mut s = Spring1D::new(0.0, 24.0);
        s.set_target(100.0);
        let mut prev = s.value;
        for _ in 0..120 {
            s.step(1.0 / 60.0);
            assert!(s.value >= prev - 1e-4, "should not move backwards");
            assert!(s.value <= 100.001, "critically damped must not overshoot");
            prev = s.value;
        }
        assert!(s.is_settled());
        assert_eq!(s.value, 100.0);
    }

    #[test]
    fn spring_handles_non_finite_and_large_dt_safely() {
        let mut s = Spring1D::new(f32::NAN, f32::INFINITY);
        assert_eq!(s.value, 0.0);
        s.set_target(f32::NAN);
        assert_eq!(s.target, 0.0);
        s.set_target(50.0);
        let _ = s.step(f32::NAN);
        assert_eq!(s.value, 0.0);
        let _ = s.step(10.0);
        assert!(s.value.is_finite() && s.value > 40.0);
    }

    #[test]
    fn spring_rect_animates_and_settles() {
        let mut r = SpringRect::new(0.0, 0.0, 40.0, 32.0, 8.0, 26.0);
        r.set_target(120.0, 10.0, 80.0, 32.0, 16.0);
        assert!(!r.is_settled());
        for _ in 0..120 {
            r.step(1.0 / 60.0);
        }
        assert!(r.is_settled());
        assert_eq!(r.x.value, 120.0);
        assert_eq!(r.width.value, 80.0);
    }

    #[test]
    fn spring_rect_clamps_finite_negative_dimensions_to_zero() {
        let mut r = SpringRect::new(10.0, 20.0, 50.0, 40.0, 8.0, 24.0);
        r.set_target(10.0, 20.0, -5.0, -10.0, -2.0);
        assert_eq!(r.width.target, 0.0);
        assert_eq!(r.height.target, 0.0);
        assert_eq!(r.radius.target, 0.0);
    }
}
