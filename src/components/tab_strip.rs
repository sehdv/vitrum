//! Browser/terminal-style closable liquid-glass tab strip with spring-sliding active tab lens.

use crate::components::{PointerEvent, UiRect, finite_or};
use crate::keybind::KeyCode;
use crate::lens::LensSpec;
use crate::spring::SpringRect;

/// Events emitted by [`GlassTabStrip`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TabStripEvent {
    Selected(usize),
    Closed(usize),
    AddRequested,
}

/// Interactive closable glass tab strip with an add button and sliding refractive active tab.
#[derive(Debug, Clone)]
pub struct GlassTabStrip {
    bounds: UiRect,
    tab_count: usize,
    active: usize,
    max_tab_width: f32,
    add_button_w: f32,
    active_lens: SpringRect,
}

impl GlassTabStrip {
    /// Creates a tab strip at `bounds` with `tab_count` (>= 1) tabs.
    #[must_use]
    pub fn new(bounds: UiRect, tab_count: usize, max_tab_width: f32) -> Self {
        let tab_count = tab_count.max(1);
        let max_tab_width = finite_or(max_tab_width, 180.0).max(48.0);
        let add_button_w = bounds.height.clamp(24.0, 40.0);
        let first = compute_tab_rect(bounds, tab_count, 0, max_tab_width, add_button_w);
        Self {
            bounds,
            tab_count,
            active: 0,
            max_tab_width,
            add_button_w,
            active_lens: SpringRect::new(first.x, first.y, first.width, first.height, 10.0, 26.0),
        }
    }

    /// Adds a new tab and activates it.
    pub fn add_tab(&mut self) -> usize {
        self.tab_count += 1;
        self.active = self.tab_count - 1;
        self.retarget();
        self.active
    }

    /// Closes tab `index` (if more than 1 tab remains) and adjusts active selection.
    pub fn close_tab(&mut self, index: usize) -> bool {
        if self.tab_count <= 1 || index >= self.tab_count {
            return false;
        }
        self.tab_count -= 1;
        if index < self.active {
            self.active -= 1;
        }
        if self.active >= self.tab_count {
            self.active = self.tab_count - 1;
        }
        self.retarget();
        true
    }

    /// Processes pointer clicks across tabs, close buttons, and the `+` add button.
    pub fn on_pointer(&mut self, event: PointerEvent) -> Option<TabStripEvent> {
        let PointerEvent::Down { x, y } = event else {
            return None;
        };
        if self.add_button_rect().hit_test(x, y, 8.0) {
            return Some(TabStripEvent::AddRequested);
        }
        for i in 0..self.tab_count {
            let r = compute_tab_rect(
                self.bounds,
                self.tab_count,
                i,
                self.max_tab_width,
                self.add_button_w,
            );
            if r.hit_test(x, y, 10.0) {
                let close_zone = UiRect::new(r.x + r.width - 22.0, r.y, 22.0, r.height);
                if self.tab_count > 1 && close_zone.hit_test(x, y, 4.0) {
                    self.close_tab(i);
                    return Some(TabStripEvent::Closed(i));
                }
                self.select(i);
                return Some(TabStripEvent::Selected(i));
            }
        }
        None
    }

    /// Right/Left selects the next or previous tab (both wrap), Home/End the
    /// first or last, Delete closes the active one. Insert asks for a new tab,
    /// like the `+` button, and leaves the strip as it is. Returns `None` for
    /// every other key that changes nothing.
    pub fn on_key(&mut self, key: KeyCode) -> Option<TabStripEvent> {
        let last = self.tab_count - 1;
        let index = match key {
            KeyCode::Right if self.active == last => 0,
            KeyCode::Right => self.active + 1,
            KeyCode::Left => self.active.checked_sub(1).unwrap_or(last),
            KeyCode::Home => 0,
            KeyCode::End => last,
            KeyCode::Delete => {
                let closed = self.active;
                return self
                    .close_tab(closed)
                    .then_some(TabStripEvent::Closed(closed));
            }
            KeyCode::Insert => return Some(TabStripEvent::AddRequested),
            _ => return None,
        };
        if index == self.active {
            return None;
        }
        self.select(index);
        Some(TabStripEvent::Selected(index))
    }

    /// Advances the active tab lens spring by `dt_secs`. Returns `true` while sliding.
    pub fn step(&mut self, dt_secs: f32) -> bool {
        self.active_lens.step(dt_secs)
    }

    /// Returns `(tab_count, active_index)`.
    #[must_use]
    pub fn state(&self) -> (usize, usize) {
        (self.tab_count, self.active)
    }

    /// Returns the GPU-ready [`LensSpec`] for the active tab pill.
    #[must_use]
    pub fn active_lens(&self) -> LensSpec {
        LensSpec {
            x: self.active_lens.x.value,
            y: self.active_lens.y.value,
            width: self.active_lens.width.value.max(1.0),
            height: self.active_lens.height.value.max(1.0),
            corner_radius: self.active_lens.radius.value,
            opacity: 1.0,
            refraction_boost: 1.35,
            rim_boost: 1.4,
            tint_rgba: [0.0, 0.0, 0.0, 0.0],
        }
    }

    fn select(&mut self, index: usize) {
        self.active = index;
        self.retarget();
    }

    fn add_button_rect(&self) -> UiRect {
        let tabs_w = self.tab_width() * self.tab_count as f32;
        UiRect::new(
            self.bounds.x + tabs_w + 4.0,
            self.bounds.y + 4.0,
            self.add_button_w,
            (self.bounds.height - 8.0).max(16.0),
        )
    }

    fn tab_width(&self) -> f32 {
        let avail = (self.bounds.width - self.add_button_w - 8.0).max(40.0);
        (avail / self.tab_count as f32).min(self.max_tab_width)
    }

    fn retarget(&mut self) {
        let r = compute_tab_rect(
            self.bounds,
            self.tab_count,
            self.active,
            self.max_tab_width,
            self.add_button_w,
        );
        self.active_lens
            .set_target(r.x, r.y, r.width, r.height, 10.0);
    }
}

fn compute_tab_rect(bounds: UiRect, count: usize, idx: usize, max_w: f32, add_w: f32) -> UiRect {
    let avail = (bounds.width - add_w - 8.0).max(40.0);
    let w = (avail / count.max(1) as f32).min(max_w);
    UiRect::new(
        bounds.x + w * idx as f32 + 2.0,
        bounds.y + 4.0,
        (w - 4.0).max(16.0),
        (bounds.height - 8.0).max(16.0),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tab_strip_adds_selects_and_closes_tabs() {
        let mut strip = GlassTabStrip::new(UiRect::new(0.0, 0.0, 600.0, 36.0), 2, 160.0);
        assert_eq!(strip.add_tab(), 2);
        assert_eq!(strip.state(), (3, 2));

        // Click tab 0
        assert_eq!(
            strip.on_pointer(PointerEvent::Down { x: 40.0, y: 18.0 }),
            Some(TabStripEvent::Selected(0))
        );
        // Click close zone on tab 0 (right edge of 160px tab)
        assert_eq!(
            strip.on_pointer(PointerEvent::Down { x: 150.0, y: 18.0 }),
            Some(TabStripEvent::Closed(0))
        );
        assert_eq!(strip.state().0, 2);
    }
}
