//! Paginated liquid-glass carousel with spring-snapping offset and indicator dot lens.

use crate::components::{PointerEvent, UiRect, finite_or};
use crate::lens::LensSpec;
use crate::spring::Spring1D;

/// Horizontal paginated liquid-glass card carousel with clickable page indicator dots.
#[derive(Debug, Clone)]
pub struct GlassCarousel {
    bounds: UiRect,
    page_count: usize,
    active: usize,
    scroll_page: Spring1D,
}

impl GlassCarousel {
    /// Creates a carousel inside `bounds` with `page_count` (`>= 1`) pages.
    #[must_use]
    pub fn new(bounds: UiRect, page_count: usize) -> Self {
        Self {
            bounds,
            page_count: page_count.max(1),
            active: 0,
            scroll_page: Spring1D::new(0.0, 20.0),
        }
    }

    /// Navigates to page `index` (clamped).
    pub fn select(&mut self, index: usize) {
        self.active = index.min(self.page_count - 1);
        self.scroll_page.set_target(self.active as f32);
    }

    /// Advances to the next page (wrapping to `0` at the end).
    pub fn next(&mut self) {
        self.select((self.active + 1) % self.page_count);
    }

    /// Moves to the previous page (wrapping to the last page from `0`).
    pub fn prev(&mut self) {
        let prev = if self.active == 0 {
            self.page_count - 1
        } else {
            self.active - 1
        };
        self.select(prev);
    }

    /// Processes pointer clicks on bottom indicator dots or left/right navigation zones.
    pub fn on_pointer(&mut self, event: PointerEvent) -> Option<usize> {
        let PointerEvent::Down { x, y } = event else {
            return None;
        };
        if !self.bounds.hit_test(x, y, 16.0) {
            return None;
        }
        for i in 0..self.page_count {
            let dot = self.dot_rect(i);
            if dot.hit_test(x, y, 0.5 * dot.height) {
                self.select(i);
                return Some(self.active);
            }
        }
        if x > self.bounds.x + 0.75 * self.bounds.width {
            self.next();
            return Some(self.active);
        }
        if x < self.bounds.x + 0.25 * self.bounds.width {
            self.prev();
            return Some(self.active);
        }
        None
    }

    /// Advances the page scroll spring by `dt_secs`. Returns `true` while sliding.
    pub fn step(&mut self, dt_secs: f32) -> bool {
        self.scroll_page.step(dt_secs)
    }

    /// Returns `(active_page, continuous_spring_offset)`.
    #[must_use]
    pub fn state(&self) -> (usize, f32) {
        (
            self.active,
            finite_or(self.scroll_page.value, self.active as f32),
        )
    }

    /// Emits the GPU [`LensSpec`] for the active page indicator pill.
    #[must_use]
    pub fn indicator_lens(&self) -> LensSpec {
        let total_w = self.page_count as f32 * 18.0;
        let start_x = self.bounds.center()[0] - 0.5 * total_w;
        let pos = finite_or(self.scroll_page.value, 0.0).clamp(0.0, (self.page_count - 1) as f32);
        let y = self.bounds.y + (self.bounds.height - 16.0).max(0.0);
        LensSpec {
            x: start_x + pos * 18.0,
            y,
            width: 14.0,
            height: 10.0,
            corner_radius: 5.0,
            opacity: 1.0,
            refraction_boost: 1.4,
            rim_boost: 1.5,
            tint_rgba: [0.0, 0.0, 0.0, 0.0],
        }
    }

    fn dot_rect(&self, index: usize) -> UiRect {
        let total_w = self.page_count as f32 * 18.0;
        let start_x = self.bounds.center()[0] - 0.5 * total_w;
        let y = self.bounds.y + (self.bounds.height - 16.0).max(0.0);
        UiRect::new(start_x + index as f32 * 18.0, y, 14.0, 10.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn carousel_wraps_pages_and_slides_indicator_lens() {
        let mut car = GlassCarousel::new(UiRect::new(0.0, 0.0, 400.0, 200.0), 3);
        car.prev();
        assert_eq!(car.state().0, 2);
        car.step(0.15);
        assert!(car.state().1 > 0.5);

        assert_eq!(
            car.on_pointer(PointerEvent::Down { x: 350.0, y: 100.0 }),
            Some(0)
        );
        assert!(car.indicator_lens().width > 0.0);
    }
}
