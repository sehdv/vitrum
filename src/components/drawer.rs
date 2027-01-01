//! Edge-docked slide-in liquid-glass drawer (`Left`, `Right`, `Top`, `Bottom`).

use crate::components::{PointerEvent, UiRect, finite_or};
use crate::keybind::KeyCode;
use crate::lens::LensSpec;
use crate::spring::Spring1D;

/// Screen edge from which a [`GlassDrawer`] slides in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DrawerEdge {
    Left,
    #[default]
    Right,
    Top,
    Bottom,
}

/// Edge-docked glass drawer with spring slide-in/out and outside-click dismissal.
#[derive(Debug, Clone)]
pub struct GlassDrawer {
    viewport: UiRect,
    edge: DrawerEdge,
    thickness: f32,
    open: bool,
    progress: Spring1D,
}

impl GlassDrawer {
    /// Creates a closed drawer docked to `edge` with depth `thickness` inside `viewport`.
    #[must_use]
    pub fn new(viewport: UiRect, edge: DrawerEdge, thickness: f32) -> Self {
        Self {
            viewport,
            edge,
            thickness: finite_or(thickness, 280.0).max(40.0),
            open: false,
            progress: Spring1D::new(0.0, 24.0),
        }
    }

    /// Opens or closes the drawer smoothly.
    pub fn set_open(&mut self, open: bool) {
        self.open = open;
        self.progress.set_target(if open { 1.0 } else { 0.0 });
    }

    /// Dismisses the drawer on outside click. Returns `true` if dismissed.
    pub fn on_pointer(&mut self, event: PointerEvent) -> bool {
        if !self.open {
            return false;
        }
        if let PointerEvent::Down { x, y } = event
            && !self.current_rect().hit_test(x, y, 0.0)
        {
            self.set_open(false);
            return true;
        }
        false
    }

    /// Escape dismisses an open drawer. Returns `true` if dismissed.
    pub fn on_key(&mut self, key: KeyCode) -> bool {
        if !self.open || key != KeyCode::Escape {
            return false;
        }
        self.set_open(false);
        true
    }

    /// Advances the slide spring by `dt_secs`. Returns `true` while sliding.
    pub fn step(&mut self, dt_secs: f32) -> bool {
        self.progress.step(dt_secs)
    }

    /// Returns whether the drawer is open.
    #[must_use]
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Returns the current animated drawer rectangle.
    #[must_use]
    pub fn current_rect(&self) -> UiRect {
        let p = self.progress.value.clamp(0.0, 1.0);
        let vp = self.viewport;
        match self.edge {
            DrawerEdge::Left => {
                let w = self.thickness.min(vp.width);
                UiRect::new(vp.x - w * (1.0 - p), vp.y, w, vp.height)
            }
            DrawerEdge::Right => {
                let w = self.thickness.min(vp.width);
                UiRect::new(vp.x + vp.width - w * p, vp.y, w, vp.height)
            }
            DrawerEdge::Top => {
                let h = self.thickness.min(vp.height);
                UiRect::new(vp.x, vp.y - h * (1.0 - p), vp.width, h)
            }
            DrawerEdge::Bottom => {
                let h = self.thickness.min(vp.height);
                UiRect::new(vp.x, vp.y + vp.height - h * p, vp.width, h)
            }
        }
    }

    /// Returns `Some(LensSpec)` while visible or sliding.
    #[must_use]
    pub fn lens_spec(&self) -> Option<LensSpec> {
        let p = self.progress.value.clamp(0.0, 1.0);
        if p <= 0.005 {
            return None;
        }
        let r = self.current_rect();
        Some(LensSpec {
            x: r.x,
            y: r.y,
            width: r.width.max(1.0),
            height: r.height.max(1.0),
            corner_radius: 16.0_f32.min(0.5 * r.width.min(r.height)),
            opacity: p,
            refraction_boost: 1.2,
            rim_boost: 1.35,
            tint_rgba: [0.0, 0.0, 0.0, 0.0],
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glass_drawer_slides_in_from_right_and_dismisses_on_outside_click() {
        let mut drawer = GlassDrawer::new(
            UiRect::new(0.0, 0.0, 1000.0, 600.0),
            DrawerEdge::Right,
            260.0,
        );
        drawer.set_open(true);
        for _ in 0..90 {
            drawer.step(1.0 / 60.0);
        }
        let r = drawer.current_rect();
        assert!((r.x - 740.0).abs() < 1.0);
        assert!(drawer.lens_spec().is_some());

        assert!(drawer.on_pointer(PointerEvent::Down { x: 100.0, y: 300.0 }));
        assert!(!drawer.is_open());
    }
}
