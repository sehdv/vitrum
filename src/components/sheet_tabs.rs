//! Vertical liquid-glass settings rail with a spring-sliding active selection pill.

use crate::components::{PointerEvent, UiRect, finite_or};
use crate::keybind::KeyCode;
use crate::lens::LensSpec;
use crate::spring::Spring1D;

/// Vertical settings/navigation rail where the active glass capsule glides between rows.
#[derive(Debug, Clone)]
pub struct GlassSheetTabs {
    bounds: UiRect,
    row_height: f32,
    gap: f32,
    count: usize,
    active: usize,
    pill_y: Spring1D,
}

impl GlassSheetTabs {
    /// Creates a vertical settings tab rail with `count` (`>= 1`) rows.
    #[must_use]
    pub fn new(bounds: UiRect, row_height: f32, gap: f32, count: usize) -> Self {
        let count = count.max(1);
        let row_height = finite_or(row_height, 36.0).clamp(20.0, 96.0);
        let gap = finite_or(gap, 6.0).clamp(0.0, 32.0);
        Self {
            bounds,
            row_height,
            gap,
            count,
            active: 0,
            pill_y: Spring1D::new(bounds.y, 28.0),
        }
    }

    /// Selects row `index` (clamped).
    pub fn select(&mut self, index: usize) {
        self.active = index.min(self.count - 1);
        self.pill_y.set_target(self.row_y(self.active));
    }

    /// Processes pointer clicks. Returns `Some(row_index)` when a row is clicked.
    pub fn on_pointer(&mut self, event: PointerEvent) -> Option<usize> {
        let PointerEvent::Down { x, y } = event else {
            return None;
        };
        for i in 0..self.count {
            let r = UiRect::new(
                self.bounds.x,
                self.row_y(i),
                self.bounds.width,
                self.row_height,
            );
            if r.hit_test(x, y, 10.0) {
                self.select(i);
                return Some(i);
            }
        }
        None
    }

    /// Moves the selection: Down/Right to the next row and Up/Left to the
    /// previous one (both wrap), Home/End to the first and last. Returns the
    /// new index, or `None` when the selection does not change.
    pub fn on_key(&mut self, key: KeyCode) -> Option<usize> {
        let last = self.count - 1;
        let index = match key {
            KeyCode::Down | KeyCode::Right if self.active == last => 0,
            KeyCode::Down | KeyCode::Right => self.active + 1,
            KeyCode::Up | KeyCode::Left => self.active.checked_sub(1).unwrap_or(last),
            KeyCode::Home => 0,
            KeyCode::End => last,
            _ => return None,
        };
        if index == self.active {
            return None;
        }
        self.select(index);
        Some(index)
    }

    /// Advances the sliding selection pill spring by `dt_secs`. Returns `true` while sliding.
    pub fn step(&mut self, dt_secs: f32) -> bool {
        self.pill_y.step(dt_secs)
    }

    /// Returns the active row index.
    #[must_use]
    pub fn active(&self) -> usize {
        self.active
    }

    /// Returns the number of rows, at least 1.
    #[must_use]
    pub fn count(&self) -> usize {
        self.count
    }

    /// Emits the GPU [`LensSpec`] for the sliding active row capsule.
    #[must_use]
    pub fn active_lens(&self) -> LensSpec {
        LensSpec {
            x: self.bounds.x,
            y: self.pill_y.value,
            width: self.bounds.width,
            height: self.row_height,
            corner_radius: 10.0,
            opacity: 1.0,
            refraction_boost: 1.4,
            rim_boost: 1.5,
            tint_rgba: [0.0, 0.0, 0.0, 0.0],
        }
    }

    fn row_y(&self, index: usize) -> f32 {
        self.bounds.y + index as f32 * (self.row_height + self.gap)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sheet_tabs_selects_row_and_glides_pill() {
        let mut rail = GlassSheetTabs::new(UiRect::new(16.0, 40.0, 180.0, 200.0), 36.0, 6.0, 4);
        assert_eq!(rail.active(), 0);
        // Click row 2: y = 40 + 2 * 42 = 124..160
        assert_eq!(
            rail.on_pointer(PointerEvent::Down { x: 80.0, y: 140.0 }),
            Some(2)
        );
        assert_eq!(rail.active(), 2);
        let y0 = rail.active_lens().y;
        rail.step(0.12);
        assert!(rail.active_lens().y > y0);
    }
}
