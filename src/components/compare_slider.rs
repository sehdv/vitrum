//! Liquid glass before/after comparison slider with pointer drag.

use crate::KeyCode;
use crate::components::{PointerEvent, UiRect, finite_or};
use crate::lens::LensSpec;
use crate::spring::Spring1D;

/// Glass before/after comparison slider.
#[derive(Debug, Clone)]
pub struct GlassCompareSlider {
    bounds: UiRect,
    split: f32,
    dragging: bool,
    split_spring: Spring1D,
}

impl GlassCompareSlider {
    /// Creates a comparison slider with initial `split` in `0.0..=1.0`.
    #[must_use]
    pub fn new(bounds: UiRect, split: f32) -> Self {
        let s = finite_or(split, 0.5).clamp(0.0, 1.0);
        Self {
            bounds,
            split: s,
            dragging: false,
            split_spring: Spring1D::new(s, 30.0),
        }
    }

    /// Sets the split ratio (`0.0..=1.0`).
    pub fn set_split(&mut self, split: f32) {
        self.split = finite_or(split, self.split).clamp(0.0, 1.0);
        self.split_spring.set_target(self.split);
    }

    /// Processes pointer press/drag/release on the comparison divider.
    pub fn on_pointer(&mut self, event: PointerEvent) -> Option<f32> {
        let map_x =
            |x: f32| -> f32 { ((x - self.bounds.x) / self.bounds.width.max(1.0)).clamp(0.0, 1.0) };
        match event {
            PointerEvent::Down { x, y } => {
                if self.bounds.hit_test(x, y, 8.0) {
                    self.dragging = true;
                    self.set_split(map_x(x));
                    return Some(self.split);
                }
                None
            }
            PointerEvent::Move { x, .. } => {
                if self.dragging {
                    self.set_split(map_x(x));
                    return Some(self.split);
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
    /// jump to the ends. Returns `Some(new_split)` whenever the split changes.
    pub fn on_key(&mut self, key: KeyCode) -> Option<f32> {
        let next = match key {
            KeyCode::Right | KeyCode::Up => self.split + 0.01,
            KeyCode::Left | KeyCode::Down => self.split - 0.01,
            KeyCode::PageUp => self.split + 0.1,
            KeyCode::PageDown => self.split - 0.1,
            KeyCode::Home => 0.0,
            KeyCode::End => 1.0,
            _ => return None,
        };
        // Summed steps miss the ends by rounding; snap within 1e-4, as the plain slider does.
        let next = if next < 1e-4 {
            0.0
        } else if next > 1.0 - 1e-4 {
            1.0
        } else {
            next
        };
        let changed = next != self.split;
        self.set_split(next);
        changed.then_some(self.split)
    }

    /// Returns the split ratio.
    #[must_use]
    pub fn split(&self) -> f32 {
        self.split
    }

    /// Returns velocity-driven fluid stretch (`>= 1.0`).
    #[must_use]
    pub fn stretch(&self) -> f32 {
        1.0 + (self.split_spring.velocity.abs() * 0.08).min(0.45)
    }

    /// Advances spring physics by `dt_secs`.
    pub fn step(&mut self, dt_secs: f32) -> bool {
        self.split_spring.step(dt_secs)
    }

    /// Produces a [`LensSpec`] for the divider handle.
    #[must_use]
    pub fn lens_spec(&self) -> LensSpec {
        let x = self.bounds.x + self.bounds.width * self.split_spring.value - 10.0;
        LensSpec::capsule(
            x,
            self.bounds.y + self.bounds.height * 0.5 - 10.0,
            20.0,
            20.0,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compare_slider_clamps_and_drags() {
        let mut cs = GlassCompareSlider::new(UiRect::new(0.0, 0.0, 220.0, 80.0), 0.5);
        assert!(
            cs.on_pointer(PointerEvent::Down { x: 110.0, y: 40.0 })
                .is_some()
        );
        assert!(
            cs.on_pointer(PointerEvent::Move { x: 165.0, y: 40.0 })
                .is_some()
        );
        assert!((cs.split() - 0.75).abs() < 1e-5);
    }
}
