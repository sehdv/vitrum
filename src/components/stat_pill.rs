//! Liquid glass delta / stat pill.

use crate::components::UiRect;
use crate::lens::LensSpec;

/// Glass delta/stat pill.
#[derive(Debug, Clone)]
pub struct GlassStatPill {
    bounds: UiRect,
    label: String,
    positive: usize,
    negative: usize,
}

impl GlassStatPill {
    /// Creates a stat pill.
    #[must_use]
    pub fn new(bounds: UiRect, label: &str, positive: usize, negative: usize) -> Self {
        Self {
            bounds,
            label: label.to_string(),
            positive,
            negative,
        }
    }

    /// Returns `(label, positive, negative)`.
    #[must_use]
    pub fn stats(&self) -> (&str, usize, usize) {
        (&self.label, self.positive, self.negative)
    }

    /// Produces a [`LensSpec`] for the pill.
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
    fn stat_pill_reports_stats() {
        let sp = GlassStatPill::new(UiRect::new(0.0, 0.0, 160.0, 26.0), "delta", 42, 7);
        assert_eq!(sp.stats(), ("delta", 42, 7));
    }
}
