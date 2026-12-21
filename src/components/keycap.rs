//! Liquid glass 3D refractive keyboard shortcut keycap.

use crate::components::UiRect;
use crate::lens::LensSpec;

/// Glass keyboard shortcut keycap.
#[derive(Debug, Clone)]
pub struct GlassKeycap {
    bounds: UiRect,
    label: String,
    pressed: bool,
}

impl GlassKeycap {
    /// Creates a keycap.
    #[must_use]
    pub fn new(bounds: UiRect, label: &str) -> Self {
        Self {
            bounds,
            label: label.to_string(),
            pressed: false,
        }
    }

    /// Toggles pressed state.
    pub fn toggle_pressed(&mut self) {
        self.pressed = !self.pressed;
    }

    /// Returns `(label, pressed)`.
    #[must_use]
    pub fn state(&self) -> (&str, bool) {
        (&self.label, self.pressed)
    }

    /// Produces a [`LensSpec`] for the keycap.
    #[must_use]
    pub fn lens_spec(&self) -> LensSpec {
        LensSpec {
            x: self.bounds.x,
            y: self.bounds.y,
            width: self.bounds.width,
            height: self.bounds.height,
            corner_radius: 7.0,
            opacity: 1.0,
            refraction_boost: if self.pressed { 1.45 } else { 1.2 },
            rim_boost: if self.pressed { 1.6 } else { 1.25 },
            tint_rgba: [0.0, 0.0, 0.0, 0.0],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keycap_toggles_pressed() {
        let mut kc = GlassKeycap::new(UiRect::new(0.0, 0.0, 36.0, 28.0), "⌘K");
        kc.toggle_pressed();
        assert_eq!(kc.state(), ("⌘K", true));
    }
}
