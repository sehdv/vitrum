//! Liquid glass pagination bar and horizontal/vertical scrollbar with fluid velocity stretch.

use crate::components::{PointerEvent, UiRect};
use crate::keybind::KeyCode;
use crate::lens::LensSpec;
use crate::spring::Spring1D;

/// Orientation of a [`GlassPagination`] track (horizontal pager/scrollbar or vertical scrollbar).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaginationAxis {
    Horizontal,
    Vertical,
}

/// Interactive glass pagination / scrollbar control with spring flow, dynamic dot count,
/// multi-dot `visible_span` (e.g. visible panes), and mouse-wheel scrolling.
#[derive(Debug, Clone)]
pub struct GlassPagination {
    bounds: UiRect,
    pages: usize,
    visible_span: usize,
    current: usize,
    axis: PaginationAxis,
    dragging: bool,
    pill_x: Spring1D,
}

impl GlassPagination {
    /// Creates a horizontal pagination control with `pages` total pages.
    #[must_use]
    pub fn new(bounds: UiRect, pages: usize, current: usize) -> Self {
        let pages = pages.max(1);
        let current = current.min(pages - 1);
        Self {
            bounds,
            pages,
            visible_span: 1,
            current,
            axis: PaginationAxis::Horizontal,
            dragging: false,
            pill_x: Spring1D::new(current as f32, 26.0),
        }
    }

    /// Sets the track orientation (`Horizontal` or `Vertical`).
    #[must_use]
    pub fn with_axis(mut self, axis: PaginationAxis) -> Self {
        self.axis = axis;
        self
    }

    /// Updates the track orientation.
    pub fn set_axis(&mut self, axis: PaginationAxis) {
        self.axis = axis;
    }

    /// Returns the track orientation.
    #[must_use]
    pub fn axis(&self) -> PaginationAxis {
        self.axis
    }

    /// Dynamically updates the total number of dots/pages (`>= 1`).
    pub fn set_pages(&mut self, pages: usize) {
        self.pages = pages.max(1);
        self.visible_span = self.visible_span.min(self.pages).max(1);
        let max_start = self.pages.saturating_sub(self.visible_span);
        if self.current > max_start {
            self.current = max_start;
            self.pill_x.set_target(max_start as f32);
        }
    }

    /// Sets how many dots/panes the active pill covers (`1..=pages`).
    pub fn set_visible_span(&mut self, span: usize) {
        self.visible_span = span.clamp(1, self.pages);
        let max_start = self.pages.saturating_sub(self.visible_span);
        if self.current > max_start {
            self.current = max_start;
            self.pill_x.set_target(max_start as f32);
        }
    }

    /// Returns how many dots/panes the active pill covers.
    #[must_use]
    pub fn visible_span(&self) -> usize {
        self.visible_span
    }

    /// Moves to `page` (0-indexed, clamped to `0..=(pages - visible_span)`).
    pub fn go_to(&mut self, page: usize) {
        let max_start = self.pages.saturating_sub(self.visible_span);
        let clamped = page.min(max_start);
        self.current = clamped;
        self.pill_x.set_target(clamped as f32);
    }

    /// Scrolls smoothly by `delta` pages (e.g. from mouse-wheel horizontal/vertical scroll).
    pub fn scroll_by(&mut self, delta: f32) {
        if !delta.is_finite() {
            return;
        }
        let max_start = self.pages.saturating_sub(self.visible_span) as f32;
        let next = (self.pill_x.target + delta).clamp(0.0, max_start);
        self.current = (next.round() as usize).min(self.pages.saturating_sub(self.visible_span));
        self.pill_x.set_target(next);
    }

    /// Sets continuous scrollbar progress in `0.0..=1.0`.
    pub fn set_progress(&mut self, progress: f32) {
        let p = if progress.is_finite() {
            progress.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let max_start = self.pages.saturating_sub(self.visible_span) as f32;
        let target = p * max_start;
        self.current = (target.round() as usize).min(self.pages.saturating_sub(self.visible_span));
        self.pill_x.set_target(target);
    }

    /// Returns the continuous spring-smoothed progress in `0.0..=1.0`.
    #[must_use]
    pub fn progress(&self) -> f32 {
        let span = self.pages.saturating_sub(self.visible_span).max(1) as f32;
        (self.pill_x.value / span).clamp(0.0, 1.0)
    }

    /// Returns the spring-smoothed leading index in `0.0..=(pages - visible_span)`.
    #[must_use]
    pub fn position(&self) -> f32 {
        let max_start = self.pages.saturating_sub(self.visible_span) as f32;
        self.pill_x.value.clamp(0.0, max_start)
    }

    /// Returns the velocity-driven fluid stretch factor (`>= 1.0`).
    #[must_use]
    pub fn stretch(&self) -> f32 {
        1.0 + (self.pill_x.velocity.abs() * 0.08).min(0.55)
    }

    /// Returns the current 0-indexed page.
    #[must_use]
    pub fn current(&self) -> usize {
        self.current
    }

    /// Returns total page count.
    #[must_use]
    pub fn pages(&self) -> usize {
        self.pages
    }

    /// Processes pointer press/drag/release along the active axis (`Horizontal` or `Vertical`).
    pub fn on_pointer(&mut self, event: PointerEvent) -> Option<usize> {
        let map_pos = |x: f32, y: f32| -> f32 {
            match self.axis {
                PaginationAxis::Horizontal => {
                    ((x - self.bounds.x) / self.bounds.width.max(1.0)).clamp(0.0, 1.0)
                }
                PaginationAxis::Vertical => {
                    ((y - self.bounds.y) / self.bounds.height.max(1.0)).clamp(0.0, 1.0)
                }
            }
        };
        match event {
            PointerEvent::Down { x, y } => {
                if self
                    .bounds
                    .hit_test(x, y, 0.5 * self.bounds.height.min(self.bounds.width))
                {
                    self.dragging = true;
                    self.set_progress(map_pos(x, y));
                    return Some(self.current);
                }
                None
            }
            PointerEvent::Move { x, y } => {
                if self.dragging {
                    self.set_progress(map_pos(x, y));
                    return Some(self.current);
                }
                None
            }
            PointerEvent::Up { .. } | PointerEvent::Leave => {
                self.dragging = false;
                None
            }
        }
    }

    /// Moves one page along the axis (Left/Right or Up/Down, also PageUp and
    /// PageDown) or to the first or last one (Home, End), without wrapping.
    /// Returns the new page, or `None` when the page does not change.
    pub fn on_key(&mut self, key: KeyCode) -> Option<usize> {
        let (back, forward) = match self.axis {
            PaginationAxis::Horizontal => (KeyCode::Left, KeyCode::Right),
            PaginationAxis::Vertical => (KeyCode::Up, KeyCode::Down),
        };
        let page = match key {
            KeyCode::PageUp => self.current.saturating_sub(1),
            KeyCode::PageDown => self.current + 1,
            KeyCode::Home => 0,
            KeyCode::End => self.pages,
            _ if key == back => self.current.saturating_sub(1),
            _ if key == forward => self.current + 1,
            _ => return None,
        };
        let before = self.current;
        // Also at an end: a pill left between pages by a scroll is aligned.
        self.go_to(page);
        (self.current != before).then_some(self.current)
    }

    /// Advances spring physics by `dt_secs`.
    pub fn step(&mut self, dt_secs: f32) -> bool {
        self.pill_x.step(dt_secs)
    }

    /// Produces a [`LensSpec`] for the active flowing pill/thumb.
    #[must_use]
    pub fn lens_spec(&self) -> LensSpec {
        let t = self.progress();
        let stretch = self.stretch();
        match self.axis {
            PaginationAxis::Horizontal => {
                let base_w =
                    (self.bounds.width * self.visible_span as f32 / self.pages as f32).max(20.0);
                let w = (base_w * stretch).min(self.bounds.width);
                let travel = (self.bounds.width - w).max(0.0);
                LensSpec::capsule(
                    self.bounds.x + travel * t,
                    self.bounds.y,
                    w,
                    self.bounds.height,
                )
            }
            PaginationAxis::Vertical => {
                let base_h =
                    (self.bounds.height * self.visible_span as f32 / self.pages as f32).max(20.0);
                let h = (base_h * stretch).min(self.bounds.height);
                let travel = (self.bounds.height - h).max(0.0);
                LensSpec::capsule(
                    self.bounds.x,
                    self.bounds.y + travel * t,
                    self.bounds.width,
                    h,
                )
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pagination_navigates() {
        let mut pg = GlassPagination::new(UiRect::new(0.0, 0.0, 180.0, 28.0), 5, 0);
        pg.go_to(3);
        assert_eq!(pg.current(), 3);
    }

    #[test]
    fn pagination_supports_vertical_scrollbar_flow_and_stretch() {
        let mut pg = GlassPagination::new(UiRect::new(0.0, 0.0, 24.0, 120.0), 5, 0)
            .with_axis(PaginationAxis::Vertical);
        assert_eq!(pg.axis(), PaginationAxis::Vertical);
        pg.set_progress(0.75);
        pg.step(0.016);
        assert!(pg.progress() > 0.0);
        assert!(pg.stretch() >= 1.0);
        assert!(pg.lens_spec().y > 0.0);
    }

    #[test]
    fn pagination_supports_dynamic_pages_visible_span_and_scroll_by() {
        let mut pg = GlassPagination::new(UiRect::new(0.0, 0.0, 180.0, 24.0), 6, 0);
        pg.set_visible_span(2);
        assert_eq!(pg.visible_span(), 2);
        pg.scroll_by(1.5);
        pg.step(0.016);
        assert!(pg.position() > 0.0);
        pg.set_pages(3);
        assert_eq!(pg.pages(), 3);
        assert!(pg.current() <= 1);
    }
}
