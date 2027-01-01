//! Liquid glass collapsible tree row for file trees and workspace outlines.

use crate::components::UiRect;
use crate::keybind::KeyCode;
use crate::lens::LensSpec;
use crate::spring::Spring1D;

/// Interactive glass tree row.
#[derive(Debug, Clone)]
pub struct GlassTreeRow {
    bounds: UiRect,
    depth: usize,
    expanded: bool,
    selected: bool,
    expand_spring: Spring1D,
}

impl GlassTreeRow {
    /// Creates a tree row at `depth`.
    #[must_use]
    pub fn new(bounds: UiRect, depth: usize, expanded: bool, selected: bool) -> Self {
        Self {
            bounds,
            depth,
            expanded,
            selected,
            expand_spring: Spring1D::new(if expanded { 1.0 } else { 0.0 }, 26.0),
        }
    }

    /// Toggles expanded state.
    pub fn toggle_expanded(&mut self) {
        self.expanded = !self.expanded;
        self.expand_spring
            .set_target(if self.expanded { 1.0 } else { 0.0 });
    }

    /// Right expands, Left collapses, Enter and Space toggle. Returns the new expanded
    /// state if it changed. The row knows nothing of children, so skip leaf rows.
    pub fn on_key(&mut self, key: KeyCode) -> Option<bool> {
        match key {
            KeyCode::Right if !self.expanded => {}
            KeyCode::Left if self.expanded => {}
            KeyCode::Enter | KeyCode::Space => {}
            _ => return None,
        }
        self.toggle_expanded();
        Some(self.expanded)
    }

    /// Sets selection state.
    pub fn set_selected(&mut self, selected: bool) {
        self.selected = selected;
    }

    /// Returns whether the row is expanded.
    #[must_use]
    pub fn is_expanded(&self) -> bool {
        self.expanded
    }

    /// Returns whether the row is selected.
    #[must_use]
    pub fn is_selected(&self) -> bool {
        self.selected
    }

    /// Returns the indentation depth.
    #[must_use]
    pub fn depth(&self) -> usize {
        self.depth
    }

    /// Advances spring physics by `dt_secs`.
    pub fn step(&mut self, dt_secs: f32) -> bool {
        self.expand_spring.step(dt_secs)
    }

    /// Produces a [`LensSpec`] for the row highlight.
    #[must_use]
    pub fn lens_spec(&self) -> LensSpec {
        LensSpec {
            x: self.bounds.x,
            y: self.bounds.y,
            width: self.bounds.width,
            height: self.bounds.height,
            corner_radius: 6.0,
            opacity: if self.selected { 1.0 } else { 0.35 },
            refraction_boost: if self.selected { 1.3 } else { 1.05 },
            rim_boost: if self.selected { 1.35 } else { 1.0 },
            tint_rgba: [0.0, 0.0, 0.0, 0.0],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tree_row_toggles() {
        let mut row = GlassTreeRow::new(UiRect::new(0.0, 0.0, 200.0, 26.0), 1, false, false);
        row.toggle_expanded();
        row.set_selected(true);
        assert!(row.is_expanded());
        assert!(row.is_selected());
    }
}
