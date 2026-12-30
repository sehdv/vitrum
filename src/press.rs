//! Press deformation: a pressed lens leans towards the touched point.

use crate::components::finite_or;
use crate::lens::LensSpec;
use crate::spring::Spring1D;

const PRESS_OMEGA: f32 = 28.0;
const RELEASE_OMEGA: f32 = 18.0;

/// Spring-animated lean of one lens towards the point where it is pressed.
#[derive(Debug, Clone, Copy)]
pub struct PressDeform {
    /// Animated touch point per axis, `0.0` at rest.
    at: [Spring1D; 2],
}

impl Default for PressDeform {
    fn default() -> Self {
        Self::new()
    }
}

impl PressDeform {
    /// Creates a deformation at rest.
    #[must_use]
    pub fn new() -> Self {
        Self {
            at: [Spring1D::new(0.0, PRESS_OMEGA); 2],
        }
    }

    /// Presses, or moves the touch point. `at` is relative to the element's centre,
    /// as a fraction of its half size (`-1.0..=1.0` per axis).
    pub fn press(&mut self, at: [f32; 2]) {
        for (spring, v) in self.at.iter_mut().zip(at) {
            spring.omega = PRESS_OMEGA;
            spring.set_target(finite_or(v, 0.0).clamp(-1.0, 1.0));
        }
    }

    /// Lets go; the lens returns to its own shape.
    pub fn release(&mut self) {
        for spring in &mut self.at {
            spring.omega = RELEASE_OMEGA;
            spring.set_target(0.0);
        }
    }

    /// Advances by `dt_secs`. Returns `true` while still moving.
    pub fn step(&mut self, dt_secs: f32) -> bool {
        let [x, y] = &mut self.at;
        // `|`, not `||`: both axes must advance.
        x.step(dt_secs) | y.step(dt_secs)
    }

    /// Returns `spec` with the current deformation.
    #[must_use]
    pub fn apply(&self, spec: LensSpec) -> LensSpec {
        // A spring retargeted mid-flight can overshoot.
        let [ax, ay] = self.at.map(|s| s.value.clamp(-1.0, 1.0));
        if ax == 0.0 && ay == 0.0 {
            return spec;
        }
        let reach = (0.17 * spec.width.min(spec.height)).clamp(0.0, 12.0);
        let (grow_w, grow_h) = (ax.abs() * reach, ay.abs() * reach);
        let (width, height) = (spec.width + grow_w, spec.height + grow_h);
        let corner_radius = (spec.corner_radius + 0.25 * grow_w.min(grow_h))
            .min(0.5 * width.min(height))
            .max(spec.corner_radius);
        LensSpec {
            // The centre moves by half the reach, which keeps the opposite side in place.
            x: spec.x + 0.5 * (ax * reach - grow_w),
            y: spec.y + 0.5 * (ay * reach - grow_h),
            width,
            height,
            corner_radius,
            ..spec
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overshoot_never_grows_beyond_the_reach() {
        let spec = LensSpec::capsule(0.0, 0.0, 300.0, 200.0);
        let mut press = PressDeform::new();
        for velocity in [1e6, -1e6] {
            press.press([1.0, -1.0]);
            for spring in &mut press.at {
                spring.velocity = velocity;
            }
            press.step(1.0 / 60.0);
            let got = press.apply(spec);
            assert!((spec.width..=spec.width + 12.0).contains(&got.width));
            assert!((spec.height..=spec.height + 12.0).contains(&got.height));
        }
    }

    #[test]
    fn both_axes_advance_and_settle_exactly_at_rest() {
        let mut press = PressDeform::new();
        press.press([1.0, -1.0]);
        assert!(press.step(1.0 / 60.0));
        assert!(press.at[0].value > 0.0 && press.at[1].value < 0.0);
        press.release();
        for _ in 0..240 {
            press.step(1.0 / 60.0);
        }
        assert!(press.at.iter().all(|s| s.value == 0.0 && s.velocity == 0.0));
    }
}
