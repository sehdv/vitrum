//! Centered liquid-glass modal dialog with spring scale-in, backdrop dim, and outside-click dismiss.

use crate::components::{PointerEvent, UiRect, finite_or};
use crate::keybind::KeyCode;
use crate::lens::LensSpec;
use crate::spring::Spring1D;

/// Centered glass modal sheet with smooth spring reveal and backdrop dim factor.
#[derive(Debug, Clone)]
pub struct GlassModal {
    viewport: UiRect,
    width: f32,
    height: f32,
    corner_radius: f32,
    open: bool,
    progress: Spring1D,
}

impl GlassModal {
    /// Creates a closed modal sized `(width x height)` centered inside `viewport`.
    #[must_use]
    pub fn new(viewport: UiRect, width: f32, height: f32, corner_radius: f32) -> Self {
        Self {
            viewport,
            width: finite_or(width, 420.0).max(60.0),
            height: finite_or(height, 260.0).max(60.0),
            corner_radius: finite_or(corner_radius, 24.0).max(0.0),
            open: false,
            progress: Spring1D::new(0.0, 26.0),
        }
    }

    /// Opens or closes the modal smoothly.
    pub fn set_open(&mut self, open: bool) {
        self.open = open;
        self.progress.set_target(if open { 1.0 } else { 0.0 });
    }

    /// Dismisses the modal when clicked outside its centered glass rect. Returns `true` if dismissed.
    pub fn on_pointer(&mut self, event: PointerEvent) -> bool {
        if !self.open {
            return false;
        }
        if let PointerEvent::Down { x, y } = event {
            let rect = self.centered_rect();
            if !rect.hit_test(x, y, self.corner_radius) {
                self.set_open(false);
                return true;
            }
        }
        false
    }

    /// Dismisses an open modal on `Escape`, like an outside click. Returns `true` if dismissed.
    pub fn on_key(&mut self, key: KeyCode) -> bool {
        if !self.open || key != KeyCode::Escape {
            return false;
        }
        self.set_open(false);
        true
    }

    /// Advances the reveal spring by `dt_secs`. Returns `true` while animating.
    pub fn step(&mut self, dt_secs: f32) -> bool {
        self.progress.step(dt_secs)
    }

    /// Returns whether the modal is logically open.
    #[must_use]
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Returns the smooth backdrop dim opacity (`0.0..=0.45`) for rendering a scrim behind the modal.
    #[must_use]
    pub fn scrim_opacity(&self) -> f32 {
        self.progress.value.clamp(0.0, 1.0) * 0.45
    }

    /// Returns `Some(LensSpec)` while visible or animating.
    #[must_use]
    pub fn lens_spec(&self) -> Option<LensSpec> {
        let p = self.progress.value.clamp(0.0, 1.0);
        if p <= 0.005 {
            return None;
        }
        let scale = 0.92 + 0.08 * p;
        let r = self.centered_rect().scaled_centered(scale);
        Some(LensSpec {
            x: r.x,
            y: r.y,
            width: r.width.max(1.0),
            height: r.height.max(1.0),
            corner_radius: self.corner_radius.min(0.5 * r.width.min(r.height)),
            opacity: p,
            refraction_boost: 1.25,
            rim_boost: 1.5,
            tint_rgba: [0.0, 0.0, 0.0, 0.0],
        })
    }

    fn centered_rect(&self) -> UiRect {
        let w = self.width.min(self.viewport.width.max(1.0));
        let h = self.height.min(self.viewport.height.max(1.0));
        UiRect::new(
            self.viewport.x + 0.5 * (self.viewport.width - w),
            self.viewport.y + 0.5 * (self.viewport.height - h),
            w,
            h,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glass_modal_opens_centers_and_dismisses_on_outside_click() {
        let mut modal = GlassModal::new(UiRect::new(0.0, 0.0, 800.0, 600.0), 400.0, 240.0, 20.0);
        assert!(modal.lens_spec().is_none());

        modal.set_open(true);
        for _ in 0..90 {
            modal.step(1.0 / 60.0);
        }
        let lens = modal.lens_spec().expect("visible modal");
        assert!((lens.x - 200.0).abs() < 1.0);
        assert!((lens.y - 180.0).abs() < 1.0);
        assert!(modal.scrim_opacity() > 0.4);

        // Inside click does not dismiss; outside click dismisses.
        assert!(!modal.on_pointer(PointerEvent::Down { x: 400.0, y: 300.0 }));
        assert!(modal.on_pointer(PointerEvent::Down { x: 10.0, y: 10.0 }));
        assert!(!modal.is_open());
    }
}
