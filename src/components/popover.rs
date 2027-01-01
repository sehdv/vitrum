//! Floating liquid-glass popover / context menu with a spring-sliding row highlight lens.

use crate::components::{PointerEvent, UiRect};
use crate::keybind::KeyCode;
use crate::lens::LensSpec;
use crate::spring::{Spring1D, SpringRect};

/// Floating vertical glass menu panel with a sliding refractive hover highlight.
#[derive(Debug, Clone)]
pub struct GlassPopover {
    bounds: UiRect,
    item_count: usize,
    row_height: f32,
    pad: f32,
    hovered: Option<usize>,
    open: bool,
    highlight: SpringRect,
    highlight_opacity: Spring1D,
}

impl GlassPopover {
    /// Creates a popover menu at `(x, y)` with `width` and `item_count` rows of `row_height`.
    #[must_use]
    pub fn new(x: f32, y: f32, width: f32, item_count: usize, row_height: f32) -> Self {
        let item_count = item_count.max(1);
        let pad = 6.0;
        let row_h = if row_height.is_finite() {
            row_height.max(20.0)
        } else {
            32.0
        };
        let width = if width.is_finite() {
            width.max(60.0)
        } else {
            160.0
        };
        let bounds = UiRect::new(x, y, width, item_count as f32 * row_h + 2.0 * pad);
        Self {
            bounds,
            item_count,
            row_height: row_h,
            pad,
            hovered: None,
            open: true,
            highlight: SpringRect::new(
                bounds.x + pad,
                bounds.y + pad,
                (bounds.width - 2.0 * pad).max(1.0),
                row_h,
                8.0,
                30.0,
            ),
            highlight_opacity: Spring1D::new(0.0, 28.0),
        }
    }

    /// Processes pointer input. Returns `Some(item_index)` when a menu item is clicked.
    /// Clicking outside closes the popover.
    pub fn on_pointer(&mut self, event: PointerEvent) -> Option<usize> {
        if !self.open {
            return None;
        }
        match event {
            PointerEvent::Move { x, y } => {
                let row = self.hit_row(x, y);
                self.hover(row);
                None
            }
            PointerEvent::Down { x, y } => {
                if let Some(idx) = self.hit_row(x, y) {
                    self.open = false;
                    Some(idx)
                } else if !self.bounds.hit_test(x, y, 14.0) {
                    self.dismiss();
                    None
                } else {
                    None
                }
            }
            PointerEvent::Leave => {
                self.hovered = None;
                self.highlight_opacity.set_target(0.0);
                None
            }
            PointerEvent::Up { .. } => None,
        }
    }

    /// Processes a key while open. Up, Down (wrapping), Home and End move the highlight,
    /// Escape closes. Returns `Some(item_index)` when Enter or Space picks the highlighted row.
    pub fn on_key(&mut self, key: KeyCode) -> Option<usize> {
        if !self.open {
            return None;
        }
        let last = self.item_count - 1;
        let row = match key {
            KeyCode::Down => self.hovered.map_or(0, |i| (i + 1) % self.item_count),
            KeyCode::Up => self.hovered.and_then(|i| i.checked_sub(1)).unwrap_or(last),
            KeyCode::Home => 0,
            KeyCode::End => last,
            KeyCode::Enter | KeyCode::Space => {
                self.open = self.hovered.is_none();
                return self.hovered;
            }
            KeyCode::Escape => {
                self.dismiss();
                return None;
            }
            _ => return None,
        };
        if self.hovered != Some(row) {
            self.hover(Some(row));
        }
        None
    }

    /// Advances highlight springs by `dt_secs`. Returns `true` while animating.
    pub fn step(&mut self, dt_secs: f32) -> bool {
        let a = self.highlight.step(dt_secs);
        let b = self.highlight_opacity.step(dt_secs);
        a || b
    }

    /// Returns whether the popover is currently open.
    #[must_use]
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Returns the number of rows.
    #[must_use]
    pub fn count(&self) -> usize {
        self.item_count
    }

    /// Returns the hovered row index, if any.
    #[must_use]
    pub fn hovered(&self) -> Option<usize> {
        self.hovered
    }

    /// Returns the popover bounds.
    #[must_use]
    pub fn bounds(&self) -> UiRect {
        self.bounds
    }

    /// Returns the GPU-ready [`LensSpec`] for the sliding hover highlight row.
    #[must_use]
    pub fn hover_lens(&self) -> Option<LensSpec> {
        let op = self.highlight_opacity.value.clamp(0.0, 1.0);
        if !self.open || op <= 0.002 {
            return None;
        }
        Some(LensSpec {
            x: self.highlight.x.value,
            y: self.highlight.y.value,
            width: self.highlight.width.value.max(1.0),
            height: self.highlight.height.value.max(1.0),
            corner_radius: self.highlight.radius.value,
            opacity: op,
            refraction_boost: 1.25,
            rim_boost: 1.35,
            tint_rgba: [0.0, 0.0, 0.0, 0.0],
        })
    }

    fn hover(&mut self, row: Option<usize>) {
        self.hovered = row;
        if let Some(idx) = row {
            self.highlight.set_target(
                self.bounds.x + self.pad,
                self.bounds.y + self.pad + idx as f32 * self.row_height,
                (self.bounds.width - 2.0 * self.pad).max(1.0),
                self.row_height,
                8.0,
            );
            self.highlight_opacity.set_target(1.0);
        } else {
            self.highlight_opacity.set_target(0.0);
        }
    }

    fn dismiss(&mut self) {
        self.open = false;
        self.hover(None);
    }

    fn hit_row(&self, x: f32, y: f32) -> Option<usize> {
        if !self.bounds.hit_test(x, y, 14.0) {
            return None;
        }
        let rel_y = y - (self.bounds.y + self.pad);
        if rel_y < 0.0 {
            return None;
        }
        let idx = (rel_y / self.row_height) as usize;
        (idx < self.item_count).then_some(idx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glass_popover_slides_hover_lens_and_selects_or_dismisses() {
        let mut menu = GlassPopover::new(50.0, 50.0, 180.0, 4, 32.0);
        menu.on_pointer(PointerEvent::Move { x: 100.0, y: 125.0 });
        assert_eq!(menu.hovered(), Some(2));
        for _ in 0..60 {
            menu.step(1.0 / 60.0);
        }
        assert!(menu.hover_lens().is_some());

        assert_eq!(
            menu.on_pointer(PointerEvent::Down { x: 100.0, y: 125.0 }),
            Some(2)
        );
        assert!(!menu.is_open());
    }

    #[test]
    fn glass_popover_handles_negative_width_and_row_height() {
        let menu = GlassPopover::new(0.0, 0.0, -50.0, 2, -10.0);
        assert!(menu.bounds().width >= 60.0);
        assert!(menu.bounds().height >= 40.0);
    }
}
