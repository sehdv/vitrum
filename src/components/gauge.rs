//! Radial liquid-glass telemetry arc gauge for FPS, latency, and thermal readouts.

use std::f32::consts::PI;

use crate::components::finite_or;
use crate::lens::LensSpec;
use crate::spring::Spring1D;

/// Smoothly spring-damped radial glass gauge (`[min..=max]`).
#[derive(Debug, Clone)]
pub struct GlassGauge {
    center: [f32; 2],
    radius: f32,
    min: f32,
    max: f32,
    value: f32,
    smoothed: Spring1D,
}

impl GlassGauge {
    /// Creates a radial gauge centered at `(cx, cy)` spanning `[min..=max]`.
    #[must_use]
    pub fn new(cx: f32, cy: f32, radius: f32, min: f32, max: f32, initial: f32) -> Self {
        let min_v = finite_or(min, 0.0);
        let max_v = finite_or(max, 100.0);
        let (lo, hi) = if min_v < max_v {
            (min_v, max_v)
        } else {
            (min_v, min_v + 1.0)
        };
        let value = finite_or(initial, lo).clamp(lo, hi);
        let norm = normalize(value, lo, hi);
        Self {
            center: [finite_or(cx, 0.0), finite_or(cy, 0.0)],
            radius: finite_or(radius, 42.0).clamp(16.0, 240.0),
            min: lo,
            max: hi,
            value,
            smoothed: Spring1D::new(norm, 18.0),
        }
    }

    /// Sets the target telemetry value (clamped to `[min, max]`, non-finite ignored).
    pub fn set_value(&mut self, value: f32) {
        if value.is_finite() {
            self.value = value.clamp(self.min, self.max);
            self.smoothed
                .set_target(normalize(value, self.min, self.max));
        }
    }

    /// Returns the value last set, clamped to the range, not where the needle is now.
    #[must_use]
    pub fn value(&self) -> f32 {
        self.value
    }

    /// Returns the lower limit of the range.
    #[must_use]
    pub fn min(&self) -> f32 {
        self.min
    }

    /// Returns the upper limit of the range.
    #[must_use]
    pub fn max(&self) -> f32 {
        self.max
    }

    /// Advances the needle/arc spring by `dt_secs`. Returns `true` while moving.
    pub fn step(&mut self, dt_secs: f32) -> bool {
        self.smoothed.step(dt_secs)
    }

    /// Returns normalized fill (`0.0..=1.0`).
    #[must_use]
    pub fn normalized(&self) -> f32 {
        self.smoothed.value.clamp(0.0, 1.0)
    }

    /// Returns needle sweep angle in radians (`-0.75π..=+0.75π` matching a 270-degree dial).
    #[must_use]
    pub fn sweep_angle_rad(&self) -> f32 {
        let span = 1.5 * PI;
        -0.75 * PI + self.normalized() * span
    }

    /// Emits the circular glass bezel [`LensSpec`] for the gauge face.
    #[must_use]
    pub fn lens(&self) -> LensSpec {
        let r = self.radius;
        let load = self.normalized();
        LensSpec {
            x: self.center[0] - r,
            y: self.center[1] - r,
            width: 2.0 * r,
            height: 2.0 * r,
            corner_radius: r,
            opacity: 1.0,
            refraction_boost: 1.2 + 0.35 * load,
            rim_boost: 1.25 + 0.45 * load,
            tint_rgba: [0.0, 0.0, 0.0, 0.0],
        }
    }
}

fn normalize(v: f32, lo: f32, hi: f32) -> f32 {
    let span = hi - lo;
    if span <= 0.0 || !v.is_finite() {
        0.0
    } else {
        ((v - lo) / span).clamp(0.0, 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gauge_normalizes_sweeps_270_degrees_and_clamps_non_finite() {
        let mut g = GlassGauge::new(80.0, 80.0, 40.0, 0.0, 240.0, 0.0);
        assert!((g.sweep_angle_rad() - (-0.75 * PI)).abs() < 1e-4);

        g.set_value(f32::NAN);
        assert_eq!(g.normalized(), 0.0);

        g.set_value(240.0);
        for _ in 0..40 {
            g.step(1.0 / 60.0);
        }
        assert!(g.normalized() > 0.9);
        assert!(g.sweep_angle_rad() > 0.5 * PI);
        assert_eq!(g.lens().width, 80.0);
    }
}
