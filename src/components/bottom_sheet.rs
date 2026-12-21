//! Liquid glass bottom sheet with spring slide-up detent.

use crate::components::UiRect;
use crate::lens::LensSpec;
use crate::spring::Spring1D;

/// Interactive glass bottom sheet.
#[derive(Debug, Clone)]
pub struct GlassBottomSheet {
    bounds: UiRect,
    open: bool,
    open_spring: Spring1D,
}

impl GlassBottomSheet {
    /// Creates a bottom sheet at `bounds`.
    #[must_use]
    pub fn new(bounds: UiRect, open: bool) -> Self {
        Self {
            bounds,
            open,
            open_spring: Spring1D::new(if open { 1.0 } else { 0.0 }, 24.0),
        }
    }

    /// Toggles the bottom sheet open state.
    pub fn toggle(&mut self) {
        self.open = !self.open;
        self.open_spring
            .set_target(if self.open { 1.0 } else { 0.0 });
    }

    /// Returns whether the sheet is open.
    #[must_use]
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Advances spring physics by `dt_secs`.
    pub fn step(&mut self, dt_secs: f32) -> bool {
        self.open_spring.step(dt_secs)
    }

    /// Produces a [`LensSpec`] for the sheet surface.
    #[must_use]
    pub fn lens_spec(&self) -> LensSpec {
        LensSpec {
            x: self.bounds.x,
            y: self.bounds.y,
            width: self.bounds.width,
            height: self.bounds.height,
            corner_radius: 16.0,
            opacity: self.open_spring.value.clamp(0.0, 1.0),
            refraction_boost: 1.25,
            rim_boost: 1.3,
            tint_rgba: [0.0, 0.0, 0.0, 0.0],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bottom_sheet_toggles() {
        let mut bs = GlassBottomSheet::new(UiRect::new(0.0, 0.0, 300.0, 120.0), false);
        bs.toggle();
        assert!(bs.is_open());
    }
}
