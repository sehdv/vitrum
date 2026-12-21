//! Frameless liquid-glass window title bar with drag-region hit-testing and caption pills.

use crate::components::{PointerEvent, UiRect, finite_or};
use crate::lens::LensSpec;
use crate::spring::Spring1D;

/// Actions emitted by clicking or dragging [`GlassTitleBar`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TitleBarEvent {
    DragStart,
    Minimize,
    MaximizeToggle,
    Close,
}

/// Custom frameless liquid-glass title bar with drag region and min/max/close caption buttons.
#[derive(Debug, Clone)]
pub struct GlassTitleBar {
    bounds: UiRect,
    button_width: f32,
    hovered_btn: Option<usize>,
    close_hover: Spring1D,
}

impl GlassTitleBar {
    /// Creates a title bar spanning `bounds` with `button_width` caption pills on the right.
    #[must_use]
    pub fn new(bounds: UiRect, button_width: f32) -> Self {
        Self {
            bounds,
            button_width: finite_or(button_width, 36.0).clamp(20.0, 64.0),
            hovered_btn: None,
            close_hover: Spring1D::new(0.0, 28.0),
        }
    }

    /// Processes pointer events; returns a [`TitleBarEvent`] for caption clicks or drag-area press.
    pub fn on_pointer(&mut self, event: PointerEvent) -> Option<TitleBarEvent> {
        match event {
            PointerEvent::Move { x, y } => {
                self.hovered_btn = if self.bounds.hit_test(x, y, 8.0) {
                    self.hit_caption(x, y)
                } else {
                    None
                };
                self.close_hover.set_target(if self.hovered_btn == Some(2) {
                    1.0
                } else {
                    0.0
                });
                None
            }
            PointerEvent::Down { x, y } => {
                if !self.bounds.hit_test(x, y, 8.0) {
                    return None;
                }
                match self.hit_caption(x, y) {
                    Some(0) => Some(TitleBarEvent::Minimize),
                    Some(1) => Some(TitleBarEvent::MaximizeToggle),
                    Some(2) => Some(TitleBarEvent::Close),
                    _ => Some(TitleBarEvent::DragStart),
                }
            }
            PointerEvent::Leave => {
                self.hovered_btn = None;
                self.close_hover.set_target(0.0);
                None
            }
            PointerEvent::Up { .. } => None,
        }
    }

    /// Advances caption hover springs by `dt_secs`. Returns `true` while animating.
    pub fn step(&mut self, dt_secs: f32) -> bool {
        self.close_hover.step(dt_secs)
    }

    /// Returns the draggable caption region (excluding the 3 right-aligned caption buttons).
    #[must_use]
    pub fn drag_region(&self) -> UiRect {
        let buttons_w = 3.0 * self.button_width + 12.0;
        UiRect::new(
            self.bounds.x,
            self.bounds.y,
            (self.bounds.width - buttons_w).max(0.0),
            self.bounds.height,
        )
    }

    /// Emits a GPU [`LensSpec`] when a caption pill is hovered.
    #[must_use]
    pub fn hovered_lens(&self) -> Option<LensSpec> {
        let idx = self.hovered_btn?;
        let r = self.caption_rect(idx);
        let boost = if idx == 2 {
            1.2 + 0.4 * self.close_hover.value
        } else {
            1.3
        };
        Some(LensSpec {
            x: r.x,
            y: r.y,
            width: r.width,
            height: r.height,
            corner_radius: 0.5 * r.height,
            opacity: 1.0,
            refraction_boost: boost,
            rim_boost: boost,
            tint_rgba: [0.0, 0.0, 0.0, 0.0],
        })
    }

    fn hit_caption(&self, x: f32, y: f32) -> Option<usize> {
        (0..3).find(|&i| self.caption_rect(i).hit_test(x, y, 8.0))
    }

    fn caption_rect(&self, idx: usize) -> UiRect {
        let pad_y = 4.0;
        let h = (self.bounds.height - 2.0 * pad_y).max(16.0);
        let right_edge = self.bounds.x + self.bounds.width - 6.0;
        let slots_from_right = 3 - idx;
        let x = right_edge - (slots_from_right as f32) * (self.button_width + 2.0);
        UiRect::new(x, self.bounds.y + pad_y, self.button_width, h)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn title_bar_distinguishes_drag_region_and_caption_buttons() {
        let mut bar = GlassTitleBar::new(UiRect::new(0.0, 0.0, 800.0, 36.0), 34.0);
        assert_eq!(
            bar.on_pointer(PointerEvent::Down { x: 120.0, y: 18.0 }),
            Some(TitleBarEvent::DragStart)
        );
        // Close button is rightmost caption slot
        let close_x = 800.0 - 6.0 - 17.0;
        bar.on_pointer(PointerEvent::Move {
            x: close_x,
            y: 18.0,
        });
        bar.step(0.15);
        assert!(bar.hovered_lens().is_some());
        assert_eq!(
            bar.on_pointer(PointerEvent::Down {
                x: close_x,
                y: 18.0
            }),
            Some(TitleBarEvent::Close)
        );
        assert!(bar.drag_region().width < 800.0);
    }
}
