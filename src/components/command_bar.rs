//! Keyboard-navigable floating liquid-glass command palette with sliding selection lens.

use crate::components::{PointerEvent, UiRect, finite_or};
use crate::lens::LensSpec;
use crate::spring::SpringRect;

/// Keyboard actions consumed by [`GlassCommandBar`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandKey {
    Up,
    Down,
    Enter,
    Escape,
}

/// Floating command palette with keyboard + pointer navigation and a sliding refractive row lens.
#[derive(Debug, Clone)]
pub struct GlassCommandBar {
    bounds: UiRect,
    item_count: usize,
    header_height: f32,
    row_height: f32,
    selected: usize,
    open: bool,
    selection_lens: SpringRect,
}

impl GlassCommandBar {
    /// Creates an open command bar at `(x, y)` with `width`, `header_height`, and `item_count` rows.
    #[must_use]
    pub fn new(
        x: f32,
        y: f32,
        width: f32,
        header_height: f32,
        row_height: f32,
        item_count: usize,
    ) -> Self {
        let item_count = item_count.max(1);
        let w = finite_or(width, 460.0).max(120.0);
        let hh = finite_or(header_height, 48.0).max(24.0);
        let rh = finite_or(row_height, 36.0).max(20.0);
        let bounds = UiRect::new(x, y, w, hh + item_count as f32 * rh + 8.0);
        let first = row_rect(bounds, hh, rh, 0);
        Self {
            bounds,
            item_count,
            header_height: hh,
            row_height: rh,
            selected: 0,
            open: true,
            selection_lens: SpringRect::new(
                first.x,
                first.y,
                first.width,
                first.height,
                10.0,
                30.0,
            ),
        }
    }

    /// Handles keyboard navigation. Returns `Some(selected_index)` on `CommandKey::Enter`.
    pub fn on_key(&mut self, key: CommandKey) -> Option<usize> {
        if !self.open {
            return None;
        }
        match key {
            CommandKey::Up => {
                self.selected = if self.selected == 0 {
                    self.item_count - 1
                } else {
                    self.selected - 1
                };
                self.retarget();
                None
            }
            CommandKey::Down => {
                self.selected = (self.selected + 1) % self.item_count;
                self.retarget();
                None
            }
            CommandKey::Enter => {
                self.open = false;
                Some(self.selected)
            }
            CommandKey::Escape => {
                self.open = false;
                None
            }
        }
    }

    /// Handles pointer hover/click across command rows. Returns `Some(index)` on click.
    pub fn on_pointer(&mut self, event: PointerEvent) -> Option<usize> {
        if !self.open {
            return None;
        }
        match event {
            PointerEvent::Move { x, y } => {
                if let Some(idx) = self.hit_row(x, y)
                    && idx != self.selected
                {
                    self.selected = idx;
                    self.retarget();
                }
                None
            }
            PointerEvent::Down { x, y } => {
                if let Some(idx) = self.hit_row(x, y) {
                    self.selected = idx;
                    self.open = false;
                    Some(idx)
                } else if !self.bounds.hit_test(x, y, 16.0) {
                    self.open = false;
                    None
                } else {
                    None
                }
            }
            PointerEvent::Up { .. } | PointerEvent::Leave => None,
        }
    }

    /// Advances selection lens spring by `dt_secs`. Returns `true` while sliding.
    pub fn step(&mut self, dt_secs: f32) -> bool {
        self.selection_lens.step(dt_secs)
    }

    /// Returns whether the command bar is open.
    #[must_use]
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Returns the currently highlighted command index.
    #[must_use]
    pub fn selected(&self) -> usize {
        self.selected
    }

    /// Returns the number of command rows.
    #[must_use]
    pub fn count(&self) -> usize {
        self.item_count
    }

    /// Returns `Some(LensSpec)` for the sliding active command row while open.
    #[must_use]
    pub fn selection_lens(&self) -> Option<LensSpec> {
        if !self.open {
            return None;
        }
        Some(LensSpec {
            x: self.selection_lens.x.value,
            y: self.selection_lens.y.value,
            width: self.selection_lens.width.value.max(1.0),
            height: self.selection_lens.height.value.max(1.0),
            corner_radius: self.selection_lens.radius.value,
            opacity: 1.0,
            refraction_boost: 1.3,
            rim_boost: 1.45,
            tint_rgba: [0.0, 0.0, 0.0, 0.0],
        })
    }

    fn retarget(&mut self) {
        let r = row_rect(
            self.bounds,
            self.header_height,
            self.row_height,
            self.selected,
        );
        self.selection_lens
            .set_target(r.x, r.y, r.width, r.height, 10.0);
    }

    fn hit_row(&self, x: f32, y: f32) -> Option<usize> {
        if !self.bounds.hit_test(x, y, 16.0) {
            return None;
        }
        let rel_y = y - (self.bounds.y + self.header_height);
        if rel_y < 0.0 {
            return None;
        }
        let idx = (rel_y / self.row_height) as usize;
        (idx < self.item_count).then_some(idx)
    }
}

fn row_rect(bounds: UiRect, header_h: f32, row_h: f32, index: usize) -> UiRect {
    let pad = 8.0;
    UiRect::new(
        bounds.x + pad,
        bounds.y + header_h + index as f32 * row_h,
        (bounds.width - 2.0 * pad).max(1.0),
        row_h,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_bar_wraps_keyboard_navigation_and_submits_on_enter() {
        let mut bar = GlassCommandBar::new(100.0, 80.0, 420.0, 44.0, 34.0, 4);
        assert_eq!(bar.selected(), 0);
        bar.on_key(CommandKey::Up);
        assert_eq!(bar.selected(), 3);
        bar.on_key(CommandKey::Down);
        assert_eq!(bar.selected(), 0);
        bar.on_key(CommandKey::Down);
        assert_eq!(bar.on_key(CommandKey::Enter), Some(1));
        assert!(!bar.is_open());
        assert!(bar.selection_lens().is_none());
    }
}
