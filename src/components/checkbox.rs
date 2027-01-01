//! Liquid glass checkbox with spring check scale and rim highlight.

use crate::components::{InteractionState, PointerEvent, UiRect};
use crate::keybind::KeyCode;
use crate::lens::LensSpec;
use crate::spring::Spring1D;

/// Interactive glass checkbox.
#[derive(Debug, Clone)]
pub struct GlassCheckbox {
    bounds: UiRect,
    checked: bool,
    state: InteractionState,
    fill_spring: Spring1D,
}

impl GlassCheckbox {
    /// Creates a checkbox at `bounds`.
    #[must_use]
    pub fn new(bounds: UiRect, checked: bool) -> Self {
        Self {
            bounds,
            checked,
            state: InteractionState::Idle,
            fill_spring: Spring1D::new(if checked { 1.0 } else { 0.0 }, 30.0),
        }
    }

    /// Toggles the checked state.
    pub fn toggle(&mut self) {
        self.checked = !self.checked;
        self.fill_spring
            .set_target(if self.checked { 1.0 } else { 0.0 });
    }

    /// Processes a pointer event; returns `true` when toggled.
    pub fn on_pointer(&mut self, event: PointerEvent) -> bool {
        if let PointerEvent::Up { x, y } = event
            && self.bounds.hit_test(x, y, 6.0)
        {
            self.toggle();
            return true;
        }
        false
    }

    /// Processes a key press; `Space` toggles. Returns `true` when toggled.
    pub fn on_key(&mut self, key: KeyCode) -> bool {
        let toggled = key == KeyCode::Space;
        if toggled {
            self.toggle();
        }
        toggled
    }

    /// Returns `true` when checked.
    #[must_use]
    pub fn is_checked(&self) -> bool {
        self.checked
    }

    /// Advances spring physics by `dt_secs`.
    pub fn step(&mut self, dt_secs: f32) -> bool {
        self.fill_spring.step(dt_secs)
    }

    /// Produces a [`LensSpec`] for the checkbox surface.
    #[must_use]
    pub fn lens_spec(&self) -> LensSpec {
        LensSpec {
            x: self.bounds.x,
            y: self.bounds.y,
            width: self.bounds.width,
            height: self.bounds.height,
            corner_radius: 6.0,
            opacity: 1.0,
            refraction_boost: if self.checked { 1.35 } else { 1.1 },
            rim_boost: if self.state == InteractionState::Hovered {
                1.4
            } else {
                1.15
            },
            tint_rgba: [0.0, 0.0, 0.0, 0.0],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checkbox_toggles_cleanly() {
        let mut cb = GlassCheckbox::new(UiRect::new(0.0, 0.0, 22.0, 22.0), false);
        assert!(!cb.is_checked());
        cb.toggle();
        assert!(cb.is_checked());
    }

    #[test]
    fn checkbox_up_toggles_inside_and_ignores_outside() {
        let mut cb = GlassCheckbox::new(UiRect::new(0.0, 0.0, 22.0, 22.0), false);
        assert!(!cb.on_pointer(PointerEvent::Up { x: 100.0, y: 100.0 }));
        assert!(!cb.is_checked());
        assert!(cb.on_pointer(PointerEvent::Up { x: 10.0, y: 10.0 }));
        assert!(cb.is_checked());
    }
}
