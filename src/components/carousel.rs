//! Paginated liquid-glass carousel with spring-snapping offset and indicator dot lens.

use crate::components::{PointerEvent, UiRect, finite_or};
use crate::keybind::KeyCode;
use crate::lens::LensSpec;
use crate::momentum::{Deceleration, Momentum, VelocityTracker, rubber_band};
use crate::spring::Spring1D;

/// Horizontal movement that turns a press into a drag.
const DRAG_SLOP_PX: f32 = 6.0;
/// Release speed limit, so the spring overshoots by less than one page.
const MAX_PAGES_PER_SEC: f32 = 50.0;

/// A held pointer that may drag the pages.
#[derive(Debug, Clone, Copy)]
struct Drag {
    down_x: f32,
    x: f32,
    /// Active page before the Down.
    page: usize,
    /// Offset before the Down, if the Down changed the page.
    saved: Option<f32>,
    /// Offset without rubber band where the drag began; `None` until it starts.
    from: Option<f32>,
}

/// Horizontal paginated liquid-glass card carousel with swipe and clickable page indicator dots.
#[derive(Debug, Clone)]
pub struct GlassCarousel {
    bounds: UiRect,
    page_count: usize,
    active: usize,
    scroll_page: Spring1D,
    drag: Option<Drag>,
    /// Samples how far the pointer has moved the shown offset, in px.
    tracker: VelocityTracker,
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
            drag: None,
            tracker: VelocityTracker::default(),
        }
    }

    /// Returns the number of pages, at least 1.
    #[must_use]
    pub fn page_count(&self) -> usize {
        self.page_count
    }

    /// Navigates to page `index` (clamped), cancelling any drag.
    pub fn select(&mut self, index: usize) {
        self.drag = None;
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

    /// Right and PageDown advance, Left and PageUp go back (both wrap), Home and End jump to
    /// the first and last page.
    ///
    /// Returns the new page, or `None` when the key left the page unchanged.
    pub fn on_key(&mut self, key: KeyCode) -> Option<usize> {
        let last = self.page_count - 1;
        match key {
            KeyCode::Right | KeyCode::PageDown if last > 0 => self.next(),
            KeyCode::Left | KeyCode::PageUp if last > 0 => self.prev(),
            KeyCode::Home if self.active > 0 => self.select(0),
            KeyCode::End if self.active < last => self.select(last),
            _ => return None,
        }
        Some(self.active)
    }

    /// Processes clicks on the indicator dots and side zones, and horizontal swipes.
    ///
    /// Returns the active page after a click, or when the event changed it.
    pub fn on_pointer(&mut self, event: PointerEvent) -> Option<usize> {
        let before = self.active;
        let clicked = match event {
            PointerEvent::Down { x, y } => {
                self.release();
                self.press(x, y)
            }
            PointerEvent::Move { x, .. } => {
                self.drag_to(x);
                None
            }
            PointerEvent::Up { x, .. } => {
                self.drag_to(x);
                self.release();
                None
            }
            PointerEvent::Leave => {
                self.release();
                None
            }
        };
        clicked.or((self.active != before).then_some(self.active))
    }

    fn press(&mut self, x: f32, y: f32) -> Option<usize> {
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
        let (page, offset) = self.state();
        let clicked = if x > self.bounds.x + 0.75 * self.bounds.width {
            self.next();
            Some(self.active)
        } else if x < self.bounds.x + 0.25 * self.bounds.width {
            self.prev();
            Some(self.active)
        } else {
            None
        };
        if self.bounds.width > 0.0 && x.is_finite() {
            self.drag = Some(Drag {
                down_x: x,
                x,
                page,
                saved: clicked.map(|_| offset),
                from: None,
            });
            self.tracker.reset(0.0);
        }
        clicked
    }

    fn drag_to(&mut self, x: f32) {
        let Some(mut drag) = self.drag else {
            return;
        };
        if !x.is_finite() {
            return;
        }
        drag.x = x;
        if drag.from.is_none() && (x - drag.down_x).abs() >= DRAG_SLOP_PX {
            drag.from = Some(self.origin(drag));
            self.active = drag.page;
        }
        if drag.from.is_some() {
            self.scroll_page.snap(self.shown(drag));
        }
        self.drag = Some(drag);
    }

    /// Ends the drag: the spring takes over towards the page the movement points at.
    fn release(&mut self) {
        let Some(drag) = self.drag.take() else {
            return;
        };
        if drag.from.is_none() {
            return;
        }
        let (width, speed) = (self.bounds.width, self.tracker.velocity());
        let rest = Momentum::new(0.0, speed, Deceleration::Fast).rest_position();
        let last = (self.page_count - 1) as f32;
        let target = (self.scroll_page.value + rest / width)
            .round()
            .clamp(drag.page.saturating_sub(1) as f32, drag.page as f32 + 1.0)
            .clamp(0.0, last);
        self.select(target as usize);
        self.scroll_page.velocity =
            finite_or(speed / width, 0.0).clamp(-MAX_PAGES_PER_SEC, MAX_PAGES_PER_SEC);
    }

    /// Offset without rubber band that the drag starts from.
    fn origin(&self, drag: Drag) -> f32 {
        let shown = drag.saved.unwrap_or(self.scroll_page.value);
        let last = (self.page_count - 1) as f32;
        let over = shown - shown.clamp(0.0, last);
        // Inverse of `rubber_band` with a viewport of one page.
        let banded = over.abs().min(0.99);
        shown - over + (banded / (0.55 * (1.0 - banded))).copysign(over)
    }

    /// Offset on screen for the pointer position of `drag`.
    fn shown(&self, drag: Drag) -> f32 {
        let pages = ((drag.x - drag.down_x) / self.bounds.width).clamp(-1e9, 1e9);
        let raw = drag.from.unwrap_or_else(|| self.origin(drag)) - pages;
        let inside = raw.clamp(0.0, (self.page_count - 1) as f32);
        inside + rubber_band(raw - inside, 1.0)
    }

    /// Advances the page scroll spring by `dt_secs`. Returns `true` while sliding or while
    /// the pointer is held: the swipe velocity is measured between these steps.
    pub fn step(&mut self, dt_secs: f32) -> bool {
        let Some(drag) = self.drag else {
            return self.slide(dt_secs);
        };
        if drag.from.is_none() {
            self.slide(dt_secs);
        }
        // The movement of the pointer alone: pages that still slide under it do not count.
        // shortcut: past an end, samples from before the drag starts use the resistance at the
        // offset of that moment, which can shift the speed by under 6 px in 80 ms; keep the
        // pointer apart from the resistance if that gets noticed.
        let still = self.shown(Drag {
            x: drag.down_x,
            ..drag
        });
        self.tracker
            .push(dt_secs, (self.shown(drag) - still) * self.bounds.width);
        true
    }

    /// Steps the spring, never further than one page past either end.
    fn slide(&mut self, dt_secs: f32) -> bool {
        let moving = self.scroll_page.step(dt_secs);
        self.scroll_page.value = self.scroll_page.value.clamp(-1.0, self.page_count as f32);
        moving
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
