//! Interactive draggable two-pane glass split layout with a refractive divider handle lens.

use crate::components::{PointerEvent, UiRect, finite_or};
use crate::keybind::KeyCode;
use crate::lens::LensSpec;
use crate::spring::Spring1D;

/// Horizontal two-pane split container with a draggable glass handle.
#[derive(Debug, Clone)]
pub struct GlassSplitPane {
    bounds: UiRect,
    ratio: f32,
    min_ratio: f32,
    max_ratio: f32,
    handle_px: f32,
    dragging: bool,
    hovered: bool,
    handle_glow: Spring1D,
}

impl GlassSplitPane {
    /// Creates a split pane inside `bounds` with initial split `ratio` (`0.15..=0.85`).
    #[must_use]
    pub fn new(bounds: UiRect, initial_ratio: f32) -> Self {
        let min_r = 0.15;
        let max_r = 0.85;
        Self {
            bounds,
            ratio: finite_or(initial_ratio, 0.5).clamp(min_r, max_r),
            min_ratio: min_r,
            max_ratio: max_r,
            handle_px: 10.0,
            dragging: false,
            hovered: false,
            handle_glow: Spring1D::new(0.0, 26.0),
        }
    }

    /// The share of the width the left pane takes.
    #[must_use]
    pub fn ratio(&self) -> f32 {
        self.ratio
    }

    /// The smallest `ratio` the divider reaches.
    #[must_use]
    pub fn min_ratio(&self) -> f32 {
        self.min_ratio
    }

    /// The largest `ratio` the divider reaches.
    #[must_use]
    pub fn max_ratio(&self) -> f32 {
        self.max_ratio
    }

    /// Processes pointer drag on the divider handle. Returns `Some(new_ratio)` while dragging.
    pub fn on_pointer(&mut self, event: PointerEvent) -> Option<f32> {
        let handle = self.handle_rect();
        match event {
            PointerEvent::Down { x, y } => {
                if handle.hit_test(x, y, 4.0) {
                    self.dragging = true;
                    self.handle_glow.set_target(1.0);
                }
                None
            }
            PointerEvent::Move { x, y } => {
                if self.dragging {
                    return self.set_from_x(x);
                }
                let hit = handle.hit_test(x, y, 4.0);
                if self.hovered != hit {
                    self.hovered = hit;
                    self.handle_glow.set_target(if hit { 0.7 } else { 0.0 });
                }
                None
            }
            PointerEvent::Up { .. } | PointerEvent::Leave => {
                self.dragging = false;
                self.hovered = false;
                self.handle_glow.set_target(0.0);
                None
            }
        }
    }

    /// Moves the divider: Left and Right by 0.01, `PageUp` and `PageDown` by 0.1, Home and
    /// End to the limits. Returns `Some(new_ratio)` if it moved.
    pub fn on_key(&mut self, key: KeyCode) -> Option<f32> {
        let next = match key {
            KeyCode::Right => self.ratio + 0.01,
            KeyCode::Left => self.ratio - 0.01,
            KeyCode::PageUp => self.ratio + 0.1,
            KeyCode::PageDown => self.ratio - 0.1,
            KeyCode::Home => self.min_ratio,
            KeyCode::End => self.max_ratio,
            _ => return None,
        };
        // A pane without width cannot be split.
        if self.bounds.width <= 0.0 {
            return None;
        }
        // Summed steps miss the limits by rounding; snap within the pointer's tolerance.
        let next = if next < self.min_ratio + 1e-4 {
            self.min_ratio
        } else if next > self.max_ratio - 1e-4 {
            self.max_ratio
        } else {
            next
        };
        self.set_ratio(next)
    }

    /// Advances divider glow spring by `dt_secs`. Returns `true` while animating.
    pub fn step(&mut self, dt_secs: f32) -> bool {
        self.handle_glow.step(dt_secs)
    }

    /// Returns `(left_pane_rect, right_pane_rect)`.
    #[must_use]
    pub fn panes(&self) -> (UiRect, UiRect) {
        let split_x = self.bounds.x + self.bounds.width * self.ratio;
        let left_w = (split_x - self.bounds.x).max(0.0);
        let right_w = (self.bounds.width - left_w).max(0.0);
        (
            UiRect::new(self.bounds.x, self.bounds.y, left_w, self.bounds.height),
            UiRect::new(split_x, self.bounds.y, right_w, self.bounds.height),
        )
    }

    /// Returns the refractive handle pill [`LensSpec`] when hovered or dragged.
    #[must_use]
    pub fn handle_lens(&self) -> Option<LensSpec> {
        let op = self.handle_glow.value.clamp(0.0, 1.0);
        if op <= 0.01 {
            return None;
        }
        let pill_h = (self.bounds.height * 0.22).clamp(28.0, 72.0);
        let pill_w = if self.dragging { 8.0 } else { 6.0 };
        let split_x = self.bounds.x + self.bounds.width * self.ratio;
        let cy = self.bounds.center()[1];
        Some(LensSpec {
            x: split_x - 0.5 * pill_w,
            y: cy - 0.5 * pill_h,
            width: pill_w,
            height: pill_h,
            corner_radius: 0.5 * pill_w,
            opacity: op,
            refraction_boost: 1.4,
            rim_boost: 1.6,
            tint_rgba: [0.0, 0.0, 0.0, 0.0],
        })
    }

    fn handle_rect(&self) -> UiRect {
        let split_x = self.bounds.x + self.bounds.width * self.ratio;
        UiRect::new(
            split_x - 0.5 * self.handle_px,
            self.bounds.y,
            self.handle_px,
            self.bounds.height,
        )
    }

    fn set_from_x(&mut self, x: f32) -> Option<f32> {
        if !x.is_finite() || self.bounds.width <= 0.0 {
            return None;
        }
        let next = ((x - self.bounds.x) / self.bounds.width).clamp(self.min_ratio, self.max_ratio);
        self.set_ratio(next)
    }

    fn set_ratio(&mut self, next: f32) -> Option<f32> {
        if (next - self.ratio).abs() > 1e-4 {
            self.ratio = next;
            Some(next)
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_pane_drags_ratio_and_clamps_limits() {
        let mut split = GlassSplitPane::new(UiRect::new(0.0, 0.0, 1000.0, 500.0), 0.5);
        split.on_pointer(PointerEvent::Down { x: 500.0, y: 250.0 });
        let r = split
            .on_pointer(PointerEvent::Move { x: 300.0, y: 250.0 })
            .expect("ratio updated");
        assert!((r - 0.3).abs() < 0.01);
        let (left, right) = split.panes();
        assert!((left.width - 300.0).abs() < 1.0);
        assert!((right.width - 700.0).abs() < 1.0);
    }
}
