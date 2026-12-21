//! Numeric `-/+` liquid-glass stepper control with clamped bounds and press feedback.

use crate::components::{PointerEvent, UiRect};
use crate::lens::LensSpec;
use crate::spring::Spring1D;

/// Numeric stepper with decrement (left) and increment (right) hit zones.
#[derive(Debug, Clone)]
pub struct GlassStepper {
    bounds: UiRect,
    value: i32,
    min: i32,
    max: i32,
    step_by: i32,
    active_side: Option<i8>,
    pulse: Spring1D,
}

impl GlassStepper {
    /// Creates a clamped numeric stepper at `bounds`.
    #[must_use]
    pub fn new(bounds: UiRect, initial: i32, min: i32, max: i32, step_by: i32) -> Self {
        let (lo, hi) = if min <= max { (min, max) } else { (max, min) };
        Self {
            bounds,
            value: initial.clamp(lo, hi),
            min: lo,
            max: hi,
            step_by: step_by.max(1),
            active_side: None,
            pulse: Spring1D::new(0.0, 30.0),
        }
    }

    /// Processes pointer clicks on the left (`-`) or right (`+`) half.
    /// Returns `Some(new_value)` whenever the value changes.
    pub fn on_pointer(&mut self, event: PointerEvent) -> Option<i32> {
        let r = 0.5 * self.bounds.height;
        match event {
            PointerEvent::Down { x, y } => {
                if !self.bounds.hit_test(x, y, r) {
                    return None;
                }
                let mid = self.bounds.center()[0];
                let delta = if x < mid {
                    self.active_side = Some(-1);
                    -self.step_by
                } else {
                    self.active_side = Some(1);
                    self.step_by
                };
                self.pulse.set_target(1.0);
                let next = self.value.saturating_add(delta).clamp(self.min, self.max);
                if next != self.value {
                    self.value = next;
                    Some(next)
                } else {
                    None
                }
            }
            PointerEvent::Up { .. } | PointerEvent::Leave => {
                self.active_side = None;
                self.pulse.set_target(0.0);
                None
            }
            PointerEvent::Move { .. } => None,
        }
    }

    /// Advances press-pulse spring by `dt_secs`. Returns `true` while animating.
    pub fn step(&mut self, dt_secs: f32) -> bool {
        self.pulse.step(dt_secs)
    }

    /// Returns the current integer value.
    #[must_use]
    pub fn value(&self) -> i32 {
        self.value
    }

    /// Returns a refractive [`LensSpec`] highlighting the pressed `-/+` half.
    #[must_use]
    pub fn active_lens(&self) -> Option<LensSpec> {
        let side = self.active_side?;
        let p = self.pulse.value.clamp(0.0, 1.0);
        if p <= 0.01 {
            return None;
        }
        let half_w = (0.5 * self.bounds.width).max(1.0);
        let x = if side < 0 {
            self.bounds.x
        } else {
            self.bounds.x + half_w
        };
        Some(LensSpec {
            x,
            y: self.bounds.y,
            width: half_w,
            height: self.bounds.height.max(1.0),
            corner_radius: 0.5 * self.bounds.height.min(half_w),
            opacity: p,
            refraction_boost: 1.45,
            rim_boost: 1.6,
            tint_rgba: [0.0, 0.0, 0.0, 0.0],
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glass_stepper_increments_decrements_and_clamps_bounds() {
        let mut st = GlassStepper::new(UiRect::new(0.0, 0.0, 100.0, 32.0), 5, 0, 10, 3);
        assert_eq!(
            st.on_pointer(PointerEvent::Down { x: 80.0, y: 16.0 }),
            Some(8)
        );
        assert_eq!(
            st.on_pointer(PointerEvent::Down { x: 80.0, y: 16.0 }),
            Some(10)
        );
        assert_eq!(st.on_pointer(PointerEvent::Down { x: 80.0, y: 16.0 }), None);
        assert_eq!(
            st.on_pointer(PointerEvent::Down { x: 20.0, y: 16.0 }),
            Some(7)
        );
        assert_eq!(st.value(), 7);
    }
}
