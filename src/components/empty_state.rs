//! Liquid glass empty state card.

use crate::components::UiRect;
use crate::lens::LensSpec;

/// Glass empty state placeholder card.
#[derive(Debug, Clone)]
pub struct GlassEmptyState {
    bounds: UiRect,
    title: String,
    subtitle: String,
}

impl GlassEmptyState {
    /// Creates an empty state card.
    #[must_use]
    pub fn new(bounds: UiRect, title: &str, subtitle: &str) -> Self {
        Self {
            bounds,
            title: title.to_string(),
            subtitle: subtitle.to_string(),
        }
    }

    /// Returns `(title, subtitle)`.
    #[must_use]
    pub fn copy(&self) -> (&str, &str) {
        (&self.title, &self.subtitle)
    }

    /// Produces a [`LensSpec`] for the card.
    #[must_use]
    pub fn lens_spec(&self) -> LensSpec {
        LensSpec {
            x: self.bounds.x,
            y: self.bounds.y,
            width: self.bounds.width,
            height: self.bounds.height,
            corner_radius: 14.0,
            opacity: 1.0,
            refraction_boost: 1.15,
            rim_boost: 1.2,
            tint_rgba: [0.0, 0.0, 0.0, 0.0],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_state_stores_copy() {
        let es = GlassEmptyState::new(UiRect::new(0.0, 0.0, 240.0, 110.0), "No PRs", "All clear");
        assert_eq!(es.copy(), ("No PRs", "All clear"));
    }
}
