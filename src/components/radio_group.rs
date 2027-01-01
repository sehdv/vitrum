//! Liquid glass radio group with spring-animated selection indicator.

use crate::KeyCode;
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

    /// Moves the selection: Down/Right to the next option and Up/Left to the
    /// previous one (both wrap), Home/End to the first and last. Returns the
    /// new index, or `None` when the selection does not change.
    pub fn on_key(&mut self, key: KeyCode) -> Option<usize> {
        let last = self.count - 1;
        let index = match key {
            KeyCode::Down | KeyCode::Right if self.selected == last => 0,
            KeyCode::Down | KeyCode::Right => self.selected + 1,
            KeyCode::Up | KeyCode::Left => self.selected.checked_sub(1).unwrap_or(last),
            KeyCode::Home => 0,
            KeyCode::End => last,
            _ => return None,
        };
        if index == self.selected {
            return None;
        }
        self.select(index);
        Some(index)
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
