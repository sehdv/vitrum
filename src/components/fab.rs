//! Floating Action Button (FAB) that expands into a vertical liquid-glass speed-dial pill.

use crate::components::{PointerEvent, UiRect, finite_or};
use crate::keybind::KeyCode;
use crate::lens::LensSpec;
use crate::spring::Spring1D;

/// Morphing liquid-glass Floating Action Button with expandable speed-dial action slots.
#[derive(Debug, Clone)]
pub struct GlassFab {
    center_x: f32,
    bottom_y: f32,
    size: f32,
    action_count: usize,
    expanded: bool,
    highlight: usize,
    open: Spring1D,
}

impl GlassFab {
    /// Creates a circular glass FAB anchored at `(center_x, bottom_y)` with diameter `size`.
    #[must_use]
    pub fn new(center_x: f32, bottom_y: f32, size: f32, action_count: usize) -> Self {
        Self {
            center_x: finite_or(center_x, 100.0),
            bottom_y: finite_or(bottom_y, 200.0),
            size: finite_or(size, 52.0).clamp(28.0, 96.0),
            action_count: action_count.clamp(1, 6),
            expanded: false,
            highlight: 0,
            open: Spring1D::new(0.0, 24.0),
        }
    }

    /// Toggles the speed-dial expansion.
    pub fn toggle(&mut self) {
        self.expanded = !self.expanded;
        self.highlight = 0;
        self.open.set_target(if self.expanded { 1.0 } else { 0.0 });
    }

    /// Processes clicks on the FAB or its expanded action slots.
    /// Returns `Some(action_idx)` when an action is clicked, or `None` when toggling/dismissing.
    pub fn on_pointer(&mut self, event: PointerEvent) -> Option<usize> {
        let PointerEvent::Down { x, y } = event else {
            return None;
        };
        let fab_rect = UiRect::new(
            self.center_x - 0.5 * self.size,
            self.bottom_y - self.size,
            self.size,
            self.size,
        );
        if fab_rect.hit_test(x, y, 0.5 * self.size) {
            self.toggle();
            return None;
        }
        if self.expanded {
            for i in 0..self.action_count {
                let r = self.action_rect(i);
                if r.hit_test(x, y, 0.5 * r.width) {
                    self.toggle();
                    return Some(i);
                }
            }
            self.toggle();
        }
        None
    }

    /// Operates the FAB by keyboard. Enter or Space expands it, or fires the highlighted action;
    /// Up and Down move the highlight with wrapping, Home and End jump to its ends, and Escape
    /// collapses. Returns what the matching click would.
    pub fn on_key(&mut self, key: KeyCode) -> Option<usize> {
        let count = self.action_count;
        match key {
            KeyCode::Enter | KeyCode::Space => {
                let action = self.highlighted();
                self.toggle();
                return action;
            }
            KeyCode::Escape if self.expanded => self.toggle(),
            KeyCode::Up if self.expanded => self.highlight = (self.highlight + 1) % count,
            KeyCode::Down if self.expanded => {
                self.highlight = (self.highlight + count - 1) % count;
            }
            KeyCode::Home if self.expanded => self.highlight = 0,
            KeyCode::End if self.expanded => self.highlight = count - 1,
            _ => {}
        }
        None
    }

    /// Returns the highlighted action, or `None` while collapsed.
    #[must_use]
    pub fn highlighted(&self) -> Option<usize> {
        self.expanded.then_some(self.highlight)
    }

    /// Returns the number of speed-dial actions, between 1 and 6.
    #[must_use]
    pub fn action_count(&self) -> usize {
        self.action_count
    }

    /// Advances the expansion spring by `dt_secs`. Returns `true` while animating.
    pub fn step(&mut self, dt_secs: f32) -> bool {
        self.open.step(dt_secs)
    }

    /// Returns whether the speed-dial is expanded.
    #[must_use]
    pub fn is_expanded(&self) -> bool {
        self.expanded
    }

    /// Returns the GPU-ready [`LensSpec`] for the morphing FAB / speed-dial capsule.
    #[must_use]
    pub fn lens_spec(&self) -> LensSpec {
        let p = self.open.value.clamp(0.0, 1.0);
        let extra_h = (self.action_count as f32) * (self.size + 8.0) * p;
        let h = self.size + extra_h;
        LensSpec {
            x: self.center_x - 0.5 * self.size,
            y: self.bottom_y - h,
            width: self.size,
            height: h,
            corner_radius: 0.5 * self.size,
            opacity: 1.0,
            refraction_boost: 1.4,
            rim_boost: 1.55,
            tint_rgba: [0.0, 0.0, 0.0, 0.0],
        }
    }

    fn action_rect(&self, index: usize) -> UiRect {
        let step = self.size + 8.0;
        UiRect::new(
            self.center_x - 0.5 * self.size,
            self.bottom_y - self.size - (index as f32 + 1.0) * step,
            self.size,
            self.size,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glass_fab_expands_vertically_and_fires_speed_dial_action() {
        let mut fab = GlassFab::new(100.0, 300.0, 48.0, 3);
        let base_h = fab.lens_spec().height;
        assert_eq!(
            fab.on_pointer(PointerEvent::Down { x: 100.0, y: 276.0 }),
            None
        );
        assert!(fab.is_expanded());
        for _ in 0..90 {
            fab.step(1.0 / 60.0);
        }
        assert!(fab.lens_spec().height > base_h + 150.0);
        // Click action 0 directly above the FAB
        assert_eq!(
            fab.on_pointer(PointerEvent::Down { x: 100.0, y: 220.0 }),
            Some(0)
        );
        assert!(!fab.is_expanded());
    }
}
