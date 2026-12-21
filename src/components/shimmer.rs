//! Liquid glass translucent shimmer / skeleton loading placeholder.

use crate::components::UiRect;
use crate::lens::LensSpec;

/// Glass shimmer placeholder.
#[derive(Debug, Clone)]
pub struct GlassShimmer {
    bounds: UiRect,
    phase: f32,
}

impl GlassShimmer {
    /// Creates a shimmer placeholder.
    #[must_use]
    pub fn new(bounds: UiRect) -> Self {
        Self { bounds, phase: 0.0 }
    }

    /// Advances the shimmer phase (`0.0..=1.0`).
    pub fn advance(&mut self, dt_secs: f32) {
        self.phase = (self.phase + dt_secs.max(0.0) * 0.8) % 1.0;
    }

    /// Returns the current phase.
    #[must_use]
    pub fn phase(&self) -> f32 {
        self.phase
    }

    /// Produces a [`LensSpec`] for the shimmer bar.
    #[must_use]
    pub fn lens_spec(&self) -> LensSpec {
        LensSpec::capsule(
            self.bounds.x,
            self.bounds.y,
            self.bounds.width,
            self.bounds.height,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shimmer_advances_phase() {
        let mut sh = GlassShimmer::new(UiRect::new(0.0, 0.0, 180.0, 16.0));
        sh.advance(0.5);
        assert!(sh.phase() > 0.0);
    }
}
