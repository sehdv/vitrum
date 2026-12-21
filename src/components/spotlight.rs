//! Liquid glass Spotlight-style command/search overlay.

use crate::components::UiRect;
use crate::lens::LensSpec;
use crate::spring::Spring1D;

/// Interactive glass Spotlight overlay.
#[derive(Debug, Clone)]
pub struct GlassSpotlight {
    bounds: UiRect,
    open: bool,
    query: String,
    scale_spring: Spring1D,
}

impl GlassSpotlight {
    /// Creates a Spotlight overlay at `bounds`.
    #[must_use]
    pub fn new(bounds: UiRect, open: bool) -> Self {
        Self {
            bounds,
            open,
            query: String::new(),
            scale_spring: Spring1D::new(if open { 1.0 } else { 0.92 }, 28.0),
        }
    }

    /// Toggles the Spotlight overlay.
    pub fn toggle(&mut self) {
        self.open = !self.open;
        self.scale_spring
            .set_target(if self.open { 1.0 } else { 0.92 });
    }

    /// Sets the search query.
    pub fn set_query(&mut self, query: &str) {
        self.query = query.to_string();
    }

    /// Returns whether Spotlight is open.
    #[must_use]
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Returns the current query string.
    #[must_use]
    pub fn query(&self) -> &str {
        &self.query
    }

    /// Advances spring physics by `dt_secs`.
    pub fn step(&mut self, dt_secs: f32) -> bool {
        self.scale_spring.step(dt_secs)
    }

    /// Produces a [`LensSpec`] for the Spotlight card.
    #[must_use]
    pub fn lens_spec(&self) -> LensSpec {
        let r = self.bounds.scaled_centered(self.scale_spring.value);
        LensSpec {
            x: r.x,
            y: r.y,
            width: r.width,
            height: r.height,
            corner_radius: 16.0,
            opacity: if self.open { 1.0 } else { 0.0 },
            refraction_boost: 1.4,
            rim_boost: 1.45,
            tint_rgba: [0.0, 0.0, 0.0, 0.0],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spotlight_toggles_and_stores_query() {
        let mut sp = GlassSpotlight::new(UiRect::new(0.0, 0.0, 360.0, 52.0), false);
        sp.toggle();
        sp.set_query("vitrum");
        assert!(sp.is_open());
        assert_eq!(sp.query(), "vitrum");
    }
}
