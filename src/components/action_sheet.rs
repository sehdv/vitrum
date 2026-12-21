//! Liquid glass action sheet with grouped action rows.

use crate::components::UiRect;
use crate::lens::LensSpec;

/// Glass action sheet.
#[derive(Debug, Clone)]
pub struct GlassActionSheet {
    bounds: UiRect,
    actions: Vec<String>,
    open: bool,
}

impl GlassActionSheet {
    /// Creates an action sheet.
    #[must_use]
    pub fn new(bounds: UiRect, actions: Vec<String>, open: bool) -> Self {
        Self {
            bounds,
            actions,
            open,
        }
    }

    /// Toggles open state.
    pub fn toggle(&mut self) {
        self.open = !self.open;
    }

    /// Returns whether open.
    #[must_use]
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Returns the action labels.
    #[must_use]
    pub fn actions(&self) -> &[String] {
        &self.actions
    }

    /// Produces a [`LensSpec`] for the sheet.
    #[must_use]
    pub fn lens_spec(&self) -> LensSpec {
        LensSpec {
            x: self.bounds.x,
            y: self.bounds.y,
            width: self.bounds.width,
            height: self.bounds.height,
            corner_radius: 14.0,
            opacity: if self.open { 1.0 } else { 0.0 },
            refraction_boost: 1.3,
            rim_boost: 1.35,
            tint_rgba: [0.0, 0.0, 0.0, 0.0],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn action_sheet_toggles() {
        let mut sheet = GlassActionSheet::new(
            UiRect::new(0.0, 0.0, 220.0, 120.0),
            vec!["Copy".into()],
            false,
        );
        sheet.toggle();
        assert!(sheet.is_open());
    }
}
