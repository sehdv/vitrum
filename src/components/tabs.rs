//! Segmented liquid-glass tab control with a spring-sliding refractive pill indicator.

use crate::KeyCode;
use crate::components::{PointerEvent, UiRect, finite_or};
use crate::lens::LensSpec;
use crate::spring::SpringRect;

/// Horizontal segmented glass tab bar with an animated refractive selection pill.
#[derive(Debug, Clone)]
pub struct GlassSegmentedTabs {
    bounds: UiRect,
    tab_count: usize,
    selected: usize,
    hovered: Option<usize>,
    inset: f32,
    pill: SpringRect,
}

impl GlassSegmentedTabs {
    /// Creates a segmented control with `tab_count` (>= 1) equal-width segments.
    #[must_use]
    pub fn new(bounds: UiRect, tab_count: usize, initial_selected: usize) -> Self {
        let tab_count = tab_count.max(1);
        let selected = initial_selected.min(tab_count - 1);
        let inset = 4.0_f32.min(0.15 * bounds.height);
        let target = segment_rect(bounds, tab_count, selected, inset);
        let radius = 0.5 * target.width.min(target.height);
        Self {
            bounds,
            tab_count,
            selected,
            hovered: None,
            inset,
            pill: SpringRect::new(
                target.x,
                target.y,
                target.width,
                target.height,
                radius,
                26.0,
            ),
        }
    }

    /// Selects tab `index` (clamped) and retargets the refractive pill spring.
    pub fn select(&mut self, index: usize) -> bool {
        let clamped = index.min(self.tab_count - 1);
        if clamped == self.selected {
            return false;
        }
        self.selected = clamped;
        let r = segment_rect(self.bounds, self.tab_count, self.selected, self.inset);
        self.pill
            .set_target(r.x, r.y, r.width, r.height, 0.5 * r.width.min(r.height));
        true
    }

    /// Handles pointer movement and clicks, returning `Some(new_index)` when selection changes.
    pub fn on_pointer(&mut self, event: PointerEvent) -> Option<usize> {
        match event {
            PointerEvent::Move { x, y } => {
                self.hovered = self.hit_segment(x, y);
                None
            }
            PointerEvent::Down { x, y } => {
                let idx = self.hit_segment(x, y)?;
                self.select(idx).then_some(idx)
            }
            PointerEvent::Up { .. } => None,
            PointerEvent::Leave => {
                self.hovered = None;
                None
            }
        }
    }

    /// Moves the selection: Right/Down to the next tab and Left/Up to the
    /// previous one (both wrap), Home/End to the first and last. Returns the
    /// new index, or `None` when the selection does not change.
    pub fn on_key(&mut self, key: KeyCode) -> Option<usize> {
        let last = self.tab_count - 1;
        let index = match key {
            KeyCode::Right | KeyCode::Down if self.selected == last => 0,
            KeyCode::Right | KeyCode::Down => self.selected + 1,
            KeyCode::Left | KeyCode::Up => self.selected.checked_sub(1).unwrap_or(last),
            KeyCode::Home => 0,
            KeyCode::End => last,
            _ => return None,
        };
        self.select(index).then_some(index)
    }

    /// Advances the pill spring by `dt_secs`. Returns `true` while sliding.
    pub fn step(&mut self, dt_secs: f32) -> bool {
        self.pill.step(dt_secs)
    }

    /// Returns the number of tabs, at least 1.
    #[must_use]
    pub fn tab_count(&self) -> usize {
        self.tab_count
    }

    /// Returns the currently selected tab index.
    #[must_use]
    pub fn selected(&self) -> usize {
        self.selected
    }

    /// Returns the currently hovered tab index, if any.
    #[must_use]
    pub fn hovered(&self) -> Option<usize> {
        self.hovered
    }

    /// Returns the GPU-ready [`LensSpec`] for the active sliding glass pill.
    #[must_use]
    pub fn active_lens(&self) -> LensSpec {
        LensSpec {
            x: self.pill.x.value,
            y: self.pill.y.value,
            width: self.pill.width.value.max(1.0),
            height: self.pill.height.value.max(1.0),
            corner_radius: self.pill.radius.value,
            opacity: 1.0,
            refraction_boost: 1.35,
            rim_boost: 1.35,
            tint_rgba: [0.0, 0.0, 0.0, 0.0],
        }
    }

    fn hit_segment(&self, x: f32, y: f32) -> Option<usize> {
        let corner = 0.5 * self.bounds.height;
        if !self.bounds.hit_test(x, y, corner) || self.bounds.width <= 0.0 {
            return None;
        }
        let rel =
            ((finite_or(x, self.bounds.x) - self.bounds.x) / self.bounds.width).clamp(0.0, 0.9999);
        Some(((rel * self.tab_count as f32) as usize).min(self.tab_count - 1))
    }
}

fn segment_rect(bounds: UiRect, count: usize, index: usize, inset: f32) -> UiRect {
    let inner_w = (bounds.width - 2.0 * inset).max(1.0);
    let inner_h = (bounds.height - 2.0 * inset).max(1.0);
    let seg_w = inner_w / count.max(1) as f32;
    UiRect::new(
        bounds.x + inset + seg_w * index as f32,
        bounds.y + inset,
        seg_w,
        inner_h,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn segmented_tabs_clicks_slide_refractive_pill_to_target_segment() {
        let mut tabs = GlassSegmentedTabs::new(UiRect::new(0.0, 0.0, 300.0, 44.0), 3, 0);
        let initial_x = tabs.active_lens().x;

        assert_eq!(
            tabs.on_pointer(PointerEvent::Down { x: 250.0, y: 22.0 }),
            Some(2)
        );
        assert_eq!(tabs.selected(), 2);

        for _ in 0..90 {
            tabs.step(1.0 / 60.0);
        }
        assert!(tabs.active_lens().x > initial_x + 180.0);
    }

    #[test]
    fn segmented_tabs_ignores_out_of_bounds_clicks() {
        let mut tabs = GlassSegmentedTabs::new(UiRect::new(20.0, 20.0, 200.0, 40.0), 2, 0);
        assert_eq!(
            tabs.on_pointer(PointerEvent::Down { x: 5.0, y: 30.0 }),
            None
        );
        assert_eq!(tabs.selected(), 0);
    }
}
