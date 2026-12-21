//! Liquid glass dropdown select control.

use crate::components::UiRect;
use crate::lens::LensSpec;
use crate::spring::Spring1D;

/// Interactive glass select / dropdown trigger.
#[derive(Debug, Clone)]
pub struct GlassSelect {
    bounds: UiRect,
    options: Vec<String>,
    selected: usize,
    open: bool,
    open_spring: Spring1D,
}

impl GlassSelect {
    /// Creates a select control with `options`.
    #[must_use]
    pub fn new(bounds: UiRect, options: Vec<String>, selected: usize) -> Self {
        let options = if options.is_empty() {
            vec!["Option 1".to_string()]
        } else {
            options
        };
        let selected = selected.min(options.len() - 1);
        Self {
            bounds,
            options,
            selected,
            open: false,
            open_spring: Spring1D::new(0.0, 26.0),
        }
    }

    /// Toggles the dropdown open state.
    pub fn toggle_open(&mut self) {
        self.open = !self.open;
        self.open_spring
            .set_target(if self.open { 1.0 } else { 0.0 });
    }

    /// Selects option `index` and closes the dropdown.
    pub fn select(&mut self, index: usize) {
        if index < self.options.len() {
            self.selected = index;
            self.open = false;
            self.open_spring.set_target(0.0);
        }
    }

    /// Returns whether the dropdown is open.
    #[must_use]
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Returns the currently selected label.
    #[must_use]
    pub fn selected_label(&self) -> &str {
        self.options
            .get(self.selected)
            .map(String::as_str)
            .unwrap_or("")
    }

    /// Returns all options.
    #[must_use]
    pub fn options(&self) -> &[String] {
        &self.options
    }

    /// Advances spring physics by `dt_secs`.
    pub fn step(&mut self, dt_secs: f32) -> bool {
        self.open_spring.step(dt_secs)
    }

    /// Produces a [`LensSpec`] for the select pill.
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
    fn select_opens_and_picks_option() {
        let mut sel = GlassSelect::new(
            UiRect::new(0.0, 0.0, 160.0, 30.0),
            vec!["Frosted".into(), "Liquid".into(), "Solid".into()],
            0,
        );
        sel.toggle_open();
        assert!(sel.is_open());
        sel.select(1);
        assert!(!sel.is_open());
        assert_eq!(sel.selected_label(), "Liquid");
    }
}
