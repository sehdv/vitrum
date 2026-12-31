//! Liquid glass rotary dial control with pointer drag, scroll, and 270° angle readout.

use crate::KeyCode;
use crate::components::{PointerEvent, UiRect, finite_or};
use crate::lens::LensSpec;
use crate::spring::Spring1D;

/// Interactive glass rotary dial (`0.0..=1.0` across `-135°..=+135°`).
#[derive(Debug, Clone)]
pub struct GlassDial {
    cx: f32,
    cy: f32,
    radius: f32,
    value: f32,
    dragging: bool,
    drag_start_x: f32,
    drag_start_val: f32,
    angle_spring: Spring1D,
}

impl GlassDial {
    /// Creates a rotary dial centered at `(cx, cy)`.
    #[must_use]
    pub fn new(cx: f32, cy: f32, radius: f32, value: f32) -> Self {
        let v = finite_or(value, 0.5).clamp(0.0, 1.0);
        Self {
            cx: finite_or(cx, 0.0),
            cy: finite_or(cy, 0.0),
            radius: finite_or(radius, 24.0).max(12.0),
            value: v,
            dragging: false,
            drag_start_x: 0.0,
            drag_start_val: v,
            angle_spring: Spring1D::new(v, 28.0),
        }
    }

    /// Sets the normalized dial value (`0.0..=1.0`).
    pub fn set_value(&mut self, value: f32) {
        self.value = finite_or(value, self.value).clamp(0.0, 1.0);
        self.angle_spring.set_target(self.value);
    }

    /// Adjusts the dial by `delta` (`-1.0..=1.0`).
    pub fn nudge(&mut self, delta: f32) {
        self.set_value(self.value + finite_or(delta, 0.0));
    }

    /// Processes pointer press/drag/release to rotate the dial horizontally.
    pub fn on_pointer(&mut self, event: PointerEvent) -> Option<f32> {
        let bounds = UiRect::new(
            self.cx - self.radius,
            self.cy - self.radius,
            self.radius * 2.0,
            self.radius * 2.0,
        );
        match event {
            PointerEvent::Down { x, y } => {
                if bounds.hit_test(x, y, self.radius) {
                    self.dragging = true;
                    self.drag_start_x = x;
                    self.drag_start_val = self.value;
                }
                None
            }
            PointerEvent::Move { x, .. } => {
                if self.dragging {
                    let dx = x - self.drag_start_x;
                    self.set_value(self.drag_start_val + dx / 180.0);
                    return Some(self.value);
                }
                None
            }
            PointerEvent::Up { .. } | PointerEvent::Leave => {
                self.dragging = false;
                None
            }
        }
    }

    /// Processes a key: arrows step by 0.01, page keys by 0.1, `Home` and `End`
    /// jump to the ends. Returns `Some(new_value)` whenever the value changes.
    pub fn on_key(&mut self, key: KeyCode) -> Option<f32> {
        let next = match key {
            KeyCode::Right | KeyCode::Up => self.value + 0.01,
            KeyCode::Left | KeyCode::Down => self.value - 0.01,
            KeyCode::PageUp => self.value + 0.1,
            KeyCode::PageDown => self.value - 0.1,
            KeyCode::Home => 0.0,
            KeyCode::End => 1.0,
            _ => return None,
        };
        // Summed steps miss the ends by rounding; snap within the slider's tolerance.
        let next = if next < 1e-4 {
            0.0
        } else if next > 1.0 - 1e-4 {
            1.0
        } else {
            next
        };
        let changed = next != self.value;
        self.set_value(next);
        changed.then_some(self.value)
    }

    /// Rotates the dial on scroll wheel input.
    pub fn on_scroll(&mut self, delta: f32) -> f32 {
        self.nudge(delta * 0.05);
        self.value
    }

    /// Returns the normalized value (`0.0..=1.0`).
    #[must_use]
    pub fn value(&self) -> f32 {
        self.value
    }

    /// Returns the current spring-smoothed angle in radians (`-135°..=+135°`).
    #[must_use]
    pub fn angle_radians(&self) -> f32 {
        (-135.0_f32 + 270.0 * self.angle_spring.value.clamp(0.0, 1.0)).to_radians()
    }

    /// Advances spring physics by `dt_secs`.
    pub fn step(&mut self, dt_secs: f32) -> bool {
        self.angle_spring.step(dt_secs)
    }

    /// Produces a [`LensSpec`] for the circular glass dial.
    #[must_use]
    pub fn lens_spec(&self) -> LensSpec {
        let d = self.radius * 2.0;
        LensSpec::capsule(self.cx - self.radius, self.cy - self.radius, d, d)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dial_clamps_and_drags() {
        let mut dial = GlassDial::new(30.0, 30.0, 24.0, 0.5);
        dial.on_pointer(PointerEvent::Down { x: 30.0, y: 30.0 });
        assert!(
            dial.on_pointer(PointerEvent::Move { x: 75.0, y: 30.0 })
                .is_some()
        );
        assert!(dial.value() > 0.5);
        dial.on_pointer(PointerEvent::Up { x: 75.0, y: 30.0 });
        assert!(dial.angle_radians().is_finite());
    }
}
