//! Liquid glass toggle switch with an expanding, spring-animated refractive thumb lens.

use crate::components::{PointerEvent, UiRect};
use crate::lens::LensSpec;
use crate::spring::Spring1D;

/// Interactive liquid-glass toggle switch whose thumb swells while pressed and slides via spring.
#[derive(Debug, Clone)]
pub struct GlassSwitch {
    bounds: UiRect,
    checked: bool,
    pressed: bool,
    progress: Spring1D,
    swell: Spring1D,
}

impl GlassSwitch {
    /// Creates a glass switch at `bounds` with initial `checked` state.
    #[must_use]
    pub fn new(bounds: UiRect, checked: bool) -> Self {
        let p = if checked { 1.0 } else { 0.0 };
        Self {
            bounds,
            checked,
            pressed: false,
            progress: Spring1D::new(p, 28.0),
            swell: Spring1D::new(1.0, 30.0),
        }
    }

    /// Toggles or sets the checked state explicitly.
    pub fn set_checked(&mut self, checked: bool) {
        self.checked = checked;
        self.progress.set_target(if checked { 1.0 } else { 0.0 });
    }

    /// Processes pointer input. Returns `Some(new_checked)` when toggled.
    pub fn on_pointer(&mut self, event: PointerEvent) -> Option<bool> {
        let radius = 0.5 * self.bounds.height;
        match event {
            PointerEvent::Down { x, y } => {
                if self.bounds.hit_test(x, y, radius) {
                    self.pressed = true;
                    self.swell.set_target(1.22);
                }
                None
            }
            PointerEvent::Up { x, y } => {
                let was_pressed = self.pressed;
                self.pressed = false;
                self.swell.set_target(1.0);
                if was_pressed && self.bounds.hit_test(x, y, radius) {
                    self.set_checked(!self.checked);
                    Some(self.checked)
                } else {
                    None
                }
            }
            PointerEvent::Leave => {
                self.pressed = false;
                self.swell.set_target(1.0);
                None
            }
            PointerEvent::Move { .. } => None,
        }
    }

    /// Advances spring animations by `dt_secs`. Returns `true` while animating.
    pub fn step(&mut self, dt_secs: f32) -> bool {
        let a = self.progress.step(dt_secs);
        let b = self.swell.step(dt_secs);
        a || b
    }

    /// Returns whether the switch is currently checked.
    #[must_use]
    pub fn is_checked(&self) -> bool {
        self.checked
    }

    /// Returns the continuous spring progress in `0.0..=1.0` for accent color blending.
    #[must_use]
    pub fn progress(&self) -> f32 {
        self.progress.value.clamp(0.0, 1.0)
    }

    /// Returns the GPU-ready [`LensSpec`] for the refractive glass thumb.
    #[must_use]
    pub fn thumb_lens(&self) -> LensSpec {
        let pad = (self.bounds.height * 0.12).clamp(2.0, 6.0);
        let thumb_h = (self.bounds.height - 2.0 * pad).max(4.0);
        let thumb_w =
            (thumb_h * self.swell.value).min((self.bounds.width - 2.0 * pad).max(thumb_h));
        let travel = (self.bounds.width - 2.0 * pad - thumb_w).max(0.0);
        let x = self.bounds.x + pad + travel * self.progress();
        let y = self.bounds.y + pad;
        LensSpec {
            x,
            y,
            width: thumb_w,
            height: thumb_h,
            corner_radius: 0.5 * thumb_h,
            opacity: 1.0,
            refraction_boost: if self.pressed { 1.55 } else { 1.3 },
            rim_boost: if self.pressed { 1.6 } else { 1.25 },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glass_switch_toggles_and_animates_thumb_across_track() {
        let mut sw = GlassSwitch::new(UiRect::new(0.0, 0.0, 60.0, 32.0), false);
        let off_x = sw.thumb_lens().x;

        assert_eq!(sw.on_pointer(PointerEvent::Down { x: 30.0, y: 16.0 }), None);
        assert_eq!(
            sw.on_pointer(PointerEvent::Up { x: 30.0, y: 16.0 }),
            Some(true)
        );
        assert!(sw.is_checked());

        for _ in 0..90 {
            sw.step(1.0 / 60.0);
        }
        assert!(sw.thumb_lens().x > off_x + 20.0);
        assert!((sw.progress() - 1.0).abs() < 0.01);
    }

    #[test]
    fn glass_switch_swells_thumb_while_pressed() {
        let mut sw = GlassSwitch::new(UiRect::new(0.0, 0.0, 64.0, 32.0), false);
        let base_w = sw.thumb_lens().width;
        sw.on_pointer(PointerEvent::Down { x: 20.0, y: 16.0 });
        for _ in 0..60 {
            sw.step(1.0 / 60.0);
        }
        assert!(sw.thumb_lens().width > base_w + 3.0);
    }
}
