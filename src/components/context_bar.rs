//! Floating selection context action toolbar (like iOS/macOS floating glass selection bar).

use crate::components::{PointerEvent, UiRect, finite_or};
use crate::keybind::KeyCode;
use crate::lens::LensSpec;
use crate::spring::{Spring1D, SpringRect};

/// Floating horizontal glass pill appearing above a text/item selection with action buttons.
#[derive(Debug, Clone)]
pub struct GlassContextBar {
    bounds: UiRect,
    action_count: usize,
    visible: bool,
    hovered: Option<usize>,
    opacity: Spring1D,
    hover_lens: SpringRect,
}

impl GlassContextBar {
    /// Creates a hidden floating context bar with `action_count` (>= 1) equal-width action slots.
    #[must_use]
    pub fn new(action_count: usize) -> Self {
        Self {
            bounds: UiRect::new(0.0, 0.0, 180.0, 36.0),
            action_count: action_count.max(1),
            visible: false,
            hovered: None,
            opacity: Spring1D::new(0.0, 30.0),
            hover_lens: SpringRect::new(0.0, 0.0, 44.0, 30.0, 15.0, 30.0),
        }
    }

    /// Whether the bar is shown and takes input; false while it fades out.
    #[must_use]
    pub fn is_visible(&self) -> bool {
        self.visible
    }

    /// Number of action slots.
    #[must_use]
    pub fn count(&self) -> usize {
        self.action_count
    }

    /// Shows the context bar centered above `selection` and clamped inside `viewport`.
    pub fn show_above(&mut self, selection: UiRect, bar_w: f32, bar_h: f32, viewport: UiRect) {
        // The fields are public: a NaN viewport would panic in `clamp`.
        let [selection, viewport] =
            [selection, viewport].map(|r| UiRect::new(r.x, r.y, r.width, r.height));
        let w = finite_or(bar_w, 200.0).max(48.0);
        let h = finite_or(bar_h, 36.0).max(24.0);
        let max_x = (viewport.x + viewport.width - w).max(viewport.x);
        let x = (selection.center()[0] - 0.5 * w).clamp(viewport.x, max_x);
        let above_y = selection.y - h - 10.0;
        let max_y = (viewport.y + viewport.height - h).max(viewport.y);
        let y = if above_y >= viewport.y {
            above_y.clamp(viewport.y, max_y)
        } else {
            (selection.y + selection.height + 10.0).clamp(viewport.y, max_y)
        };
        self.bounds = UiRect::new(x, y, w, h);
        self.visible = true;
        self.hovered = None;
        self.opacity.set_target(1.0);
    }

    /// Hides the context bar smoothly.
    pub fn hide(&mut self) {
        self.visible = false;
        self.hovered = None;
        self.opacity.set_target(0.0);
    }

    /// Processes pointer input. Returns `Some(action_index)` when an action is clicked.
    pub fn on_pointer(&mut self, event: PointerEvent) -> Option<usize> {
        if !self.visible {
            return None;
        }
        match event {
            PointerEvent::Move { x, y } => {
                let hit = self.hit_action(x, y);
                if let Some(idx) = hit {
                    let r = self.action_rect(idx);
                    let radius = 0.5 * r.width.min(r.height);
                    if self.hovered.is_none() {
                        // No highlight to glide from: start on the action.
                        self.hover_lens =
                            SpringRect::new(r.x, r.y, r.width, r.height, radius, 30.0);
                    } else {
                        self.hover_lens
                            .set_target(r.x, r.y, r.width, r.height, radius);
                    }
                }
                self.hovered = hit;
                None
            }
            PointerEvent::Down { x, y } => {
                if let Some(idx) = self.hit_action(x, y) {
                    self.hide();
                    Some(idx)
                } else {
                    self.hide();
                    None
                }
            }
            PointerEvent::Leave => {
                self.hovered = None;
                None
            }
            PointerEvent::Up { .. } => None,
        }
    }

    /// Processes a key, returning `Some(action_index)` on Enter or Space over a hovered action.
    ///
    /// Arrows (wrapping), Home and End move the hover as the pointer would; Escape hides the bar.
    pub fn on_key(&mut self, key: KeyCode) -> Option<usize> {
        if !self.visible {
            return None;
        }
        let last = self.action_count - 1;
        let index = match key {
            KeyCode::Right => self.hovered.map_or(0, |i| (i + 1) % self.action_count),
            KeyCode::Left => self.hovered.and_then(|i| i.checked_sub(1)).unwrap_or(last),
            KeyCode::Home => 0,
            KeyCode::End => last,
            KeyCode::Enter | KeyCode::Space => {
                let clicked = self.hovered?;
                self.hide();
                return Some(clicked);
            }
            KeyCode::Escape => {
                self.hide();
                return None;
            }
            _ => return None,
        };
        // The middle of the slot as `hit_action` divides the bar: `action_rect` is at least
        // 1 px wide, so its centre can fall in another slot when there are many actions.
        let x = self.bounds.x + self.bounds.width * (index as f32 + 0.5) / self.action_count as f32;
        let [_, y] = self.bounds.center();
        self.on_pointer(PointerEvent::Move { x, y })
    }

    /// Advances springs by `dt_secs`. Returns `true` while animating.
    pub fn step(&mut self, dt_secs: f32) -> bool {
        let a = self.opacity.step(dt_secs);
        let b = self.hover_lens.step(dt_secs);
        a || b
    }

    /// Returns the bar capsule [`LensSpec`] while visible.
    #[must_use]
    pub fn bar_lens(&self) -> Option<LensSpec> {
        let op = self.opacity.value.clamp(0.0, 1.0);
        if op <= 0.005 {
            return None;
        }
        Some(LensSpec {
            x: self.bounds.x,
            y: self.bounds.y,
            width: self.bounds.width,
            height: self.bounds.height,
            corner_radius: 0.5 * self.bounds.height,
            opacity: op,
            refraction_boost: 1.4,
            rim_boost: 1.5,
            tint_rgba: [0.0, 0.0, 0.0, 0.0],
        })
    }

    /// The highlighted action of the open bar, the one Enter would run.
    #[must_use]
    pub fn hovered(&self) -> Option<usize> {
        self.hovered
    }

    /// Returns the [`LensSpec`] of the highlighted action, once the bar can be seen.
    #[must_use]
    pub fn hover_lens(&self) -> Option<LensSpec> {
        self.hovered?;
        let bar = self.bar_lens()?;
        Some(LensSpec {
            x: self.hover_lens.x.value,
            y: self.hover_lens.y.value,
            width: self.hover_lens.width.value.max(1.0),
            height: self.hover_lens.height.value.max(1.0),
            corner_radius: self.hover_lens.radius.value,
            opacity: bar.opacity,
            refraction_boost: 1.3,
            rim_boost: 1.4,
            tint_rgba: [0.0, 0.0, 0.0, 0.0],
        })
    }

    fn hit_action(&self, x: f32, y: f32) -> Option<usize> {
        if !self.bounds.hit_test(x, y, 0.5 * self.bounds.height) || self.bounds.width <= 0.0 {
            return None;
        }
        let rel = ((x - self.bounds.x) / self.bounds.width).clamp(0.0, 0.9999);
        Some(((rel * self.action_count as f32) as usize).min(self.action_count - 1))
    }

    fn action_rect(&self, idx: usize) -> UiRect {
        let pad = 3.0;
        let w = (self.bounds.width - 2.0 * pad) / self.action_count as f32;
        UiRect::new(
            self.bounds.x + pad + w * idx as f32,
            self.bounds.y + pad,
            w.max(1.0),
            (self.bounds.height - 2.0 * pad).max(1.0),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn context_bar_shows_above_selection_and_clicks_action() {
        let mut bar = GlassContextBar::new(4);
        let vp = UiRect::new(0.0, 0.0, 600.0, 400.0);
        bar.show_above(UiRect::new(200.0, 180.0, 100.0, 24.0), 200.0, 36.0, vp);
        for _ in 0..60 {
            bar.step(1.0 / 60.0);
        }
        let lens = bar.bar_lens().expect("visible bar");
        assert!(lens.y < 180.0);
        assert_eq!(
            bar.on_pointer(PointerEvent::Down {
                x: lens.x + 175.0,
                y: lens.y + 18.0
            }),
            Some(3)
        );
    }
}
