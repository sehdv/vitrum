//! Liquid glass star rating control.

use crate::components::UiRect;
use crate::lens::LensSpec;
use crate::spring::Spring1D;

/// Interactive glass star rating (`0..=max_stars`).
#[derive(Debug, Clone)]
pub struct GlassRating {
    bounds: UiRect,
    max_stars: usize,
    rating: usize,
    glow: Spring1D,
}

impl GlassRating {
    /// Creates a rating control with `max_stars` (at least 1).
    #[must_use]
    pub fn new(bounds: UiRect, max_stars: usize, rating: usize) -> Self {
        let max_stars = max_stars.max(1);
        let rating = rating.min(max_stars);
        Self {
            bounds,
            max_stars,
            rating,
            glow: Spring1D::new(rating as f32, 24.0),
        }
    }

    /// Sets the rating (`0..=max_stars`).
    pub fn set_rating(&mut self, rating: usize) {
        self.rating = rating.min(self.max_stars);
        self.glow.set_target(self.rating as f32);
    }

    /// Returns the current rating.
    #[must_use]
    pub fn rating(&self) -> usize {
        self.rating
    }

    /// Returns the maximum star count.
    #[must_use]
    pub fn max_stars(&self) -> usize {
        self.max_stars
    }

    /// Advances spring physics by `dt_secs`.
    pub fn step(&mut self, dt_secs: f32) -> bool {
        self.glow.step(dt_secs)
    }

    /// Produces a [`LensSpec`] for the rating bar.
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
    fn rating_clamps_to_max() {
        let mut r = GlassRating::new(UiRect::new(0.0, 0.0, 140.0, 26.0), 5, 3);
        r.set_rating(8);
        assert_eq!(r.rating(), 5);
    }
}
