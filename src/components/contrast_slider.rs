//! Liquid glass contrast/opacity slider with continuous drag, scroll, and clickable preset stops.

use crate::KeyCode;
use crate::components::{PointerEvent, UiRect, finite_or};
use crate::lens::LensSpec;
use crate::spring::Spring1D;

/// Interactive glass contrast slider with optional preset stops (e.g. `0.20, 0.36, 0.60, 0.85`).
#[derive(Debug, Clone)]
pub struct GlassContrastSlider {
    bounds: UiRect,
    value: f32,
    presets: Vec<f32>,
    dragging: bool,
    thumb_x: Spring1D,
}

impl GlassContrastSlider {
    /// Creates a contrast slider at `bounds` with initial `value` in `0.0..=1.0`.
    #[must_use]
    pub fn new(bounds: UiRect, value: f32, presets: Vec<f32>) -> Self {
        let v = finite_or(value, 0.36).clamp(0.0, 1.0);
        let presets = if presets.is_empty() {
            vec![0.20, 0.36, 0.60, 0.85]
        } else {
            presets
                .into_iter()
                .map(|p| finite_or(p, 0.5).clamp(0.0, 1.0))
                .collect()
        };
        Self {
            bounds,
            value: v,
            presets,
            dragging: false,
            thumb_x: Spring1D::new(v, 32.0),
        }
    }

    /// Updates the preset stops.
    pub fn set_presets(&mut self, presets: Vec<f32>) {
        self.presets = presets
            .into_iter()
            .map(|p| finite_or(p, 0.5).clamp(0.0, 1.0))
            .collect();
    }

    /// Sets the slider value (`0.0..=1.0`).
    pub fn set_value(&mut self, value: f32) {
        self.value = finite_or(value, self.value).clamp(0.0, 1.0);
        self.thumb_x.set_target(self.value);
    }

    /// Snaps to the preset stop at `index` if valid.
    pub fn select_preset(&mut self, index: usize) {
        if let Some(&p) = self.presets.get(index) {
            self.set_value(p);
        }
    }

    /// Processes pointer press/drag/release on the slider track.
    pub fn on_pointer(&mut self, event: PointerEvent) -> Option<f32> {
        let map_x =
            |x: f32| -> f32 { ((x - self.bounds.x) / self.bounds.width.max(1.0)).clamp(0.0, 1.0) };
        match event {
            PointerEvent::Down { x, y } => {
                if self.bounds.hit_test(x, y, 0.5 * self.bounds.height) {
                    self.dragging = true;
                    self.set_value(map_x(x));
                    return Some(self.value);
                }
                None
            }
            PointerEvent::Move { x, .. } => {
                if self.dragging {
                    self.set_value(map_x(x));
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
    /// jump to the ends, `1` to `9` pick that preset. Returns `Some(new_value)`
    /// whenever the value changes.
    pub fn on_key(&mut self, key: KeyCode) -> Option<f32> {
        let before = self.value;
        let step = match key {
            KeyCode::Right | KeyCode::Up => 0.01,
            KeyCode::Left | KeyCode::Down => -0.01,
            KeyCode::PageUp => 0.1,
            KeyCode::PageDown => -0.1,
            KeyCode::Home => -1.0,
            KeyCode::End => 1.0,
            KeyCode::Char(c @ '1'..='9') => {
                self.select_preset(c as usize - '1' as usize);
                return (self.value != before).then_some(self.value);
            }
            _ => return None,
        };
        // Summed steps miss the ends by rounding; snap within 1e-4.
        let next = before + step;
        self.set_value(if next < 1e-4 {
            0.0
        } else if next > 1.0 - 1e-4 {
            1.0
        } else {
            next
        });
        (self.value != before).then_some(self.value)
    }

    /// Adjusts the slider value on scroll wheel input.
    pub fn on_scroll(&mut self, delta: f32) -> f32 {
        if delta.is_finite() {
            self.set_value(self.value + delta * 0.05);
        }
        self.value
    }

    /// Returns the current value in `0.0..=1.0`.
    #[must_use]
    pub fn value(&self) -> f32 {
        self.value
    }

    /// Returns the configured preset stops.
    #[must_use]
    pub fn presets(&self) -> &[f32] {
        &self.presets
    }

    /// Returns velocity-driven fluid stretch (`>= 1.0`).
    #[must_use]
    pub fn stretch(&self) -> f32 {
        1.0 + (self.thumb_x.velocity.abs() * 0.08).min(0.45)
    }

    /// Advances spring physics by `dt_secs`.
    pub fn step(&mut self, dt_secs: f32) -> bool {
        self.thumb_x.step(dt_secs)
    }

    /// Produces a [`LensSpec`] for the active glass thumb.
    #[must_use]
    pub fn lens_spec(&self) -> LensSpec {
        let r = self.bounds.height.max(16.0);
        let travel = (self.bounds.width - r).max(0.0);
        LensSpec::capsule(
            self.bounds.x + travel * self.thumb_x.value,
            self.bounds.y,
            r,
            r,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contrast_slider_snaps_to_presets_and_drags() {
        let mut s = GlassContrastSlider::new(UiRect::new(0.0, 0.0, 200.0, 24.0), 0.36, vec![]);
        s.select_preset(3);
        assert!((s.value() - 0.85).abs() < 1e-5);
        assert!(
            s.on_pointer(PointerEvent::Down { x: 100.0, y: 12.0 })
                .is_some()
        );
        assert!((s.value() - 0.50).abs() < 1e-5);
        s.on_scroll(2.0);
        assert!((s.value() - 0.60).abs() < 1e-5);
    }
}
