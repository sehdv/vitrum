//! Liquid glass lifecycle status pill.

use crate::components::UiRect;
use crate::lens::LensSpec;

/// Generic lifecycle tone for a status pill.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusTone {
    Active,
    Draft,
    Complete,
    Closed,
}

/// Glass status pill with numeric/id badge and tone.
#[derive(Debug, Clone)]
pub struct GlassStatusPill {
    bounds: UiRect,
    code: u32,
    tone: StatusTone,
}

impl GlassStatusPill {
    /// Creates a status pill for `code`.
    #[must_use]
    pub fn new(bounds: UiRect, code: u32, tone: StatusTone) -> Self {
        Self { bounds, code, tone }
    }

    /// Cycles through status tones for interactive preview.
    pub fn cycle_tone(&mut self) {
        self.tone = match self.tone {
            StatusTone::Active => StatusTone::Draft,
            StatusTone::Draft => StatusTone::Complete,
            StatusTone::Complete => StatusTone::Closed,
            StatusTone::Closed => StatusTone::Active,
        };
    }

    /// Returns `(code, tone)`.
    #[must_use]
    pub fn info(&self) -> (u32, StatusTone) {
        (self.code, self.tone)
    }

    /// Produces a [`LensSpec`] for the status pill.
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
    fn status_pill_cycles_tone() {
        let mut sp =
            GlassStatusPill::new(UiRect::new(0.0, 0.0, 96.0, 26.0), 910, StatusTone::Active);
        sp.cycle_tone();
        assert_eq!(sp.info(), (910, StatusTone::Draft));
    }
}
