//! Liquid glass compact calendar date pill.

use crate::components::UiRect;
use crate::lens::LensSpec;

/// Glass calendar date pill.
#[derive(Debug, Clone)]
pub struct GlassCalendarPill {
    bounds: UiRect,
    day_label: String,
    date_num: u8,
    selected: bool,
}

impl GlassCalendarPill {
    /// Creates a calendar pill.
    #[must_use]
    pub fn new(bounds: UiRect, day_label: &str, date_num: u8, selected: bool) -> Self {
        Self {
            bounds,
            day_label: day_label.to_string(),
            date_num,
            selected,
        }
    }

    /// Toggles selection.
    pub fn toggle(&mut self) {
        self.selected = !self.selected;
    }

    /// Returns `(day_label, date_num, selected)`.
    #[must_use]
    pub fn state(&self) -> (&str, u8, bool) {
        (&self.day_label, self.date_num, self.selected)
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
    fn calendar_pill_toggles() {
        let mut cp = GlassCalendarPill::new(UiRect::new(0.0, 0.0, 48.0, 56.0), "MON", 21, false);
        cp.toggle();
        assert_eq!(cp.state(), ("MON", 21, true));
    }
}
