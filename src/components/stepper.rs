//! Numeric `-/+` liquid-glass stepper control with clamped bounds and press feedback.

use crate::components::{PointerEvent, UiRect};
use crate::keybind::KeyCode;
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
    /// Seconds until a key press releases itself; keys send no release event.
    key_hold: f32,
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
            key_hold: 0.0,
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
                let (side, delta) = if x < mid {
                    (-1, -self.step_by)
                } else {
                    (1, self.step_by)
                };
                self.key_hold = 0.0;
                self.press(side);
                self.set_value(self.value.saturating_add(delta))
            }
            PointerEvent::Up { .. } | PointerEvent::Leave => {
                self.release();
                None
            }
            PointerEvent::Move { .. } => None,
        }
    }

    /// Arrows move one step, `PageUp`/`PageDown` ten, `Home`/`End` to the bounds,
    /// with a short press pulse on the matching half.
    /// Returns `Some(new_value)` whenever the value changes.
    pub fn on_key(&mut self, key: KeyCode) -> Option<i32> {
        // Unsigned: ten steps can be longer than `i32::MAX`.
        let page = self.step_by.unsigned_abs().saturating_mul(10);
        let next = match key {
            KeyCode::Up | KeyCode::Right => self.value.saturating_add(self.step_by),
            KeyCode::Down | KeyCode::Left => self.value.saturating_sub(self.step_by),
            KeyCode::PageUp => self.value.saturating_add_unsigned(page),
            KeyCode::PageDown => self.value.saturating_sub_unsigned(page),
            KeyCode::Home => self.min,
            KeyCode::End => self.max,
            _ => return None,
        };
        let old = self.value;
        let next = self.set_value(next)?;
        // A held pointer press keeps its highlight.
        if self.active_side.is_none() || self.key_hold > 0.0 {
            self.press(if next < old { -1 } else { 1 });
            self.key_hold = 0.12;
        }
        Some(next)
    }

    /// Advances press-pulse spring by `dt_secs`. Returns `true` while animating.
    pub fn step(&mut self, dt_secs: f32) -> bool {
        if self.key_hold > 0.0 && dt_secs.is_finite() && dt_secs > 0.0 {
            self.key_hold -= dt_secs;
            if self.key_hold <= 0.0 {
                self.release();
            }
        }
        self.pulse.step(dt_secs) || self.key_hold > 0.0
    }

    fn press(&mut self, side: i8) {
        self.active_side = Some(side);
        self.pulse.set_target(1.0);
    }

    fn release(&mut self) {
        self.key_hold = 0.0;
        self.active_side = None;
        self.pulse.set_target(0.0);
    }

    fn set_value(&mut self, value: i32) -> Option<i32> {
        let next = value.clamp(self.min, self.max);
        if next == self.value {
            return None;
        }
        self.value = next;
        Some(next)
    }

    /// Returns the current integer value.
    #[must_use]
    pub fn value(&self) -> i32 {
        self.value
    }

    /// Returns the lowest value in use.
    #[must_use]
    pub fn min(&self) -> i32 {
        self.min
    }

    /// Returns the highest value in use.
    #[must_use]
    pub fn max(&self) -> i32 {
        self.max
    }

    /// Returns the step in use, at least 1.
    #[must_use]
    pub fn step_by(&self) -> i32 {
        self.step_by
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
