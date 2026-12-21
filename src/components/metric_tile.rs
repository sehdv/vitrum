//! Liquid glass KPI / telemetry metric tile.

use crate::components::UiRect;
use crate::lens::LensSpec;

/// Glass telemetry metric tile.
#[derive(Debug, Clone)]
pub struct GlassMetricTile {
    bounds: UiRect,
    label: String,
    value: String,
    delta: String,
}

impl GlassMetricTile {
    /// Creates a metric tile.
    #[must_use]
    pub fn new(bounds: UiRect, label: &str, value: &str, delta: &str) -> Self {
        Self {
            bounds,
            label: label.to_string(),
            value: value.to_string(),
            delta: delta.to_string(),
        }
    }

    /// Updates the displayed value and delta.
    pub fn set_reading(&mut self, value: &str, delta: &str) {
        self.value = value.to_string();
        self.delta = delta.to_string();
    }

    /// Returns `(label, value, delta)`.
    #[must_use]
    pub fn reading(&self) -> (&str, &str, &str) {
        (&self.label, &self.value, &self.delta)
    }

    /// Produces a [`LensSpec`] for the tile.
    #[must_use]
    pub fn lens_spec(&self) -> LensSpec {
        LensSpec {
            x: self.bounds.x,
            y: self.bounds.y,
            width: self.bounds.width,
            height: self.bounds.height,
            corner_radius: 12.0,
            opacity: 1.0,
            refraction_boost: 1.2,
            rim_boost: 1.25,
            tint_rgba: [0.0, 0.0, 0.0, 0.0],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn metric_tile_updates_reading() {
        let mut tile =
            GlassMetricTile::new(UiRect::new(0.0, 0.0, 140.0, 72.0), "FPS", "120", "+4%");
        tile.set_reading("144", "+20%");
        assert_eq!(tile.reading(), ("FPS", "144", "+20%"));
    }
}
