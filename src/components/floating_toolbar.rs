//! Liquid glass floating toolbar with active tool highlight.

use crate::components::UiRect;
use crate::lens::LensSpec;
use crate::spring::Spring1D;

/// Interactive glass floating toolbar.
#[derive(Debug, Clone)]
pub struct GlassFloatingToolbar {
    bounds: UiRect,
    item_count: usize,
    active: usize,
    pill_x: Spring1D,
}

impl GlassFloatingToolbar {
    /// Creates a floating toolbar with `item_count` tools.
    #[must_use]
    pub fn new(bounds: UiRect, item_count: usize, active: usize) -> Self {
        let item_count = item_count.max(1);
        let active = active.min(item_count - 1);
        Self {
            bounds,
            item_count,
            active,
            pill_x: Spring1D::new(active as f32, 30.0),
        }
    }

    /// Selects tool `index`.
    pub fn select(&mut self, index: usize) {
        if index < self.item_count {
            self.active = index;
            self.pill_x.set_target(index as f32);
        }
    }

    /// Returns the active tool index.
    #[must_use]
    pub fn active(&self) -> usize {
        self.active
    }

    /// Returns the number of tools, at least 1.
    #[must_use]
    pub fn count(&self) -> usize {
        self.item_count
    }

    /// Advances spring physics by `dt_secs`.
    pub fn step(&mut self, dt_secs: f32) -> bool {
        self.pill_x.step(dt_secs)
    }

    /// Produces a [`LensSpec`] for the active tool pill.
    #[must_use]
    pub fn lens_spec(&self) -> LensSpec {
        let slot_w = self.bounds.width / self.item_count as f32;
        LensSpec::capsule(
            self.bounds.x + self.pill_x.value * slot_w,
            self.bounds.y,
            slot_w,
            self.bounds.height,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn floating_toolbar_selects_tool() {
        let mut tb = GlassFloatingToolbar::new(UiRect::new(0.0, 0.0, 200.0, 34.0), 4, 0);
        tb.select(2);
        assert_eq!(tb.active(), 2);
    }
}
