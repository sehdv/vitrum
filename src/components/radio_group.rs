//! Liquid glass radio group with spring-animated selection indicator.

use crate::components::UiRect;
use crate::lens::LensSpec;
use crate::spring::Spring1D;

/// Interactive glass radio group.
#[derive(Debug, Clone)]
pub struct GlassRadioGroup {
    bounds: UiRect,
    count: usize,
    selected: usize,
    indicator_y: Spring1D,
}

impl GlassRadioGroup {
    /// Creates a radio group with `count` options.
    #[must_use]
    pub fn new(bounds: UiRect, count: usize, selected: usize) -> Self {
        let count = count.max(1);
        let selected = selected.min(count - 1);
        Self {
            bounds,
            count,
            selected,
            indicator_y: Spring1D::new(selected as f32, 28.0),
        }
    }

    /// Selects option `index`.
    pub fn select(&mut self, index: usize) {
        if index < self.count {
            self.selected = index;
            self.indicator_y.set_target(index as f32);
        }
    }

    /// Returns the selected index.
    #[must_use]
    pub fn selected(&self) -> usize {
        self.selected
    }

    /// Returns the number of options.
    #[must_use]
    pub fn count(&self) -> usize {
        self.count
    }

    /// Advances spring physics by `dt_secs`.
    pub fn step(&mut self, dt_secs: f32) -> bool {
        self.indicator_y.step(dt_secs)
    }

    /// Produces a [`LensSpec`] for the active radio indicator.
    #[must_use]
    pub fn lens_spec(&self) -> LensSpec {
        let row_h = (self.bounds.height / self.count as f32).max(18.0);
        LensSpec::capsule(
            self.bounds.x,
            self.bounds.y + self.indicator_y.value * row_h,
            row_h,
            row_h,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn radio_group_selects_within_bounds() {
        let mut rg = GlassRadioGroup::new(UiRect::new(0.0, 0.0, 140.0, 72.0), 3, 0);
        rg.select(2);
        assert_eq!(rg.selected(), 2);
        rg.select(99);
        assert_eq!(rg.selected(), 2);
    }
}
