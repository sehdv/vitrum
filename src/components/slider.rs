//! Liquid glass slider with a magnifying refractive thumb lens that swells while dragging.

use crate::KeyCode;
use crate::components::{PointerEvent, UiRect, finite_or};
use crate::lens::LensSpec;
use crate::spring::Spring1D;

/// Horizontal glass slider with normalized value `0.0..=1.0` and a spring-swelling scrub lens.
#[derive(Debug, Clone)]
pub struct GlassSlider {
    bounds: UiRect,
    value: f32,
    dragging: bool,
    thumb_scale: Spring1D,
}

impl GlassSlider {
    /// Creates a glass slider at `bounds` with initial value clamped to `0.0..=1.0`.
    #[must_use]
    pub fn new(bounds: UiRect, initial_value: f32) -> Self {
        Self {
            bounds,
            value: finite_or(initial_value, 0.0).clamp(0.0, 1.0),
            dragging: false,
            thumb_scale: Spring1D::new(1.0, 28.0),
        }
    }

    /// Sets the slider value directly (sanitized to `0.0..=1.0`).
    pub fn set_value(&mut self, value: f32) {
        if value.is_finite() {
            self.value = value.clamp(0.0, 1.0);
        }
    }

    /// Processes pointer input. Returns `Some(new_value)` whenever the value changes.
    pub fn on_pointer(&mut self, event: PointerEvent) -> Option<f32> {
        let radius = 0.5 * self.bounds.height;
        match event {
            PointerEvent::Down { x, y } => {
                if self.bounds.hit_test(x, y, radius) {
                    self.dragging = true;
                    self.thumb_scale.set_target(1.32);
                    return self.update_from_x(x);
                }
                None
            }
            PointerEvent::Move { x, .. } if self.dragging => self.update_from_x(x),
            PointerEvent::Up { .. } | PointerEvent::Leave => {
                self.dragging = false;
                self.thumb_scale.set_target(1.0);
                None
            }
            PointerEvent::Move { .. } => None,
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
        // Summed steps miss the ends by rounding; snap within the pointer's tolerance.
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

    /// Advances the thumb-swell spring by `dt_secs`. Returns `true` while animating.
    pub fn step(&mut self, dt_secs: f32) -> bool {
        self.thumb_scale.step(dt_secs)
    }

    /// Returns the current normalized slider value (`0.0..=1.0`).
    #[must_use]
    pub fn value(&self) -> f32 {
        self.value
    }

    /// Returns `true` while the user is actively dragging the slider.
    #[must_use]
    pub fn is_dragging(&self) -> bool {
        self.dragging
    }

    /// Returns the GPU-ready [`LensSpec`] for the magnifying refractive thumb lens.
    #[must_use]
    pub fn thumb_lens(&self) -> LensSpec {
        let base_h = self.bounds.height.max(16.0);
        let base_w = (base_h * 1.35).min(self.bounds.width.max(base_h));
        let s = self.thumb_scale.value;
        let w = base_w * s;
        let h = base_h * s;
        let cx = self.bounds.x + self.value * self.bounds.width;
        let cy = self.bounds.y + 0.5 * self.bounds.height;
        LensSpec {
            x: cx - 0.5 * w,
            y: cy - 0.5 * h,
            width: w,
            height: h,
            corner_radius: 0.5 * h,
            opacity: 1.0,
            refraction_boost: if self.dragging { 1.65 } else { 1.3 },
            rim_boost: if self.dragging { 1.7 } else { 1.3 },
            tint_rgba: [0.0, 0.0, 0.0, 0.0],
        }
    }

    fn update_from_x(&mut self, x: f32) -> Option<f32> {
        if !x.is_finite() || self.bounds.width <= 0.0 {
            return None;
        }
        let next = ((x - self.bounds.x) / self.bounds.width).clamp(0.0, 1.0);
        if (next - self.value).abs() > 1e-4 {
            self.value = next;
            Some(next)
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glass_slider_drags_value_and_magnifies_thumb_lens() {
        let mut slider = GlassSlider::new(UiRect::new(20.0, 10.0, 200.0, 24.0), 0.0);
        let base_w = slider.thumb_lens().width;

        let v1 = slider
            .on_pointer(PointerEvent::Down { x: 120.0, y: 22.0 })
            .expect("down updates value");
        assert!((v1 - 0.5).abs() < 0.01);
        assert!(slider.is_dragging());

        for _ in 0..60 {
            slider.step(1.0 / 60.0);
        }
        assert!(slider.thumb_lens().width > base_w * 1.25);

        let v2 = slider
            .on_pointer(PointerEvent::Move { x: 260.0, y: 22.0 })
            .expect("clamped move");
        assert!((v2 - 1.0).abs() < 0.001);

        slider.on_pointer(PointerEvent::Up { x: 260.0, y: 22.0 });
        assert!(!slider.is_dragging());
    }
}
