//! Dynamic-Island / notification toast pill with spring morphing and auto-dismiss timer.

use crate::components::UiRect;
use crate::lens::LensSpec;
use crate::spring::{Spring1D, SpringRect};

/// Display state of a [`GlassToast`] dynamic pill.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToastState {
    Hidden,
    Compact,
    Expanded,
}

/// Floating liquid-glass notification island with smooth enter/expand/dismiss springs.
#[derive(Debug, Clone)]
pub struct GlassToast {
    anchor_cx: f32,
    anchor_y: f32,
    state: ToastState,
    rect: SpringRect,
    opacity: Spring1D,
    remaining_secs: Option<f32>,
}

impl GlassToast {
    /// Creates a hidden toast anchored horizontally at `anchor_cx` and top `anchor_y`.
    #[must_use]
    pub fn new(anchor_cx: f32, anchor_y: f32) -> Self {
        let cx = if anchor_cx.is_finite() {
            anchor_cx
        } else {
            0.0
        };
        let y = if anchor_y.is_finite() { anchor_y } else { 0.0 };
        Self {
            anchor_cx: cx,
            anchor_y: y,
            state: ToastState::Hidden,
            rect: SpringRect::new(cx - 60.0, y, 120.0, 32.0, 16.0, 24.0),
            opacity: Spring1D::new(0.0, 26.0),
            remaining_secs: None,
        }
    }

    /// Shows the toast in compact pill form with an optional auto-dismiss timeout in seconds.
    pub fn show_compact(&mut self, width: f32, height: f32, auto_dismiss_secs: Option<f32>) {
        let r = self.centered_rect(width, height);
        self.state = ToastState::Compact;
        self.rect
            .set_target(r.x, r.y, r.width, r.height, 0.5 * r.height);
        self.opacity.set_target(1.0);
        self.remaining_secs = auto_dismiss_secs.filter(|t| t.is_finite() && *t > 0.0);
    }

    /// Expands the toast into a richer notification card.
    pub fn expand(&mut self, width: f32, height: f32) {
        let r = self.centered_rect(width, height);
        self.state = ToastState::Expanded;
        self.rect
            .set_target(r.x, r.y, r.width, r.height, 22.0_f32.min(0.5 * r.height));
        self.opacity.set_target(1.0);
        self.remaining_secs = None;
    }

    /// Dismisses the toast smoothly.
    pub fn dismiss(&mut self) {
        self.state = ToastState::Hidden;
        self.opacity.set_target(0.0);
        self.remaining_secs = None;
    }

    /// Advances springs and auto-dismiss timer by `dt_secs`. Returns `true` while animating.
    pub fn step(&mut self, dt_secs: f32) -> bool {
        if dt_secs.is_finite()
            && dt_secs > 0.0
            && let Some(rem) = &mut self.remaining_secs
        {
            *rem -= dt_secs;
            if *rem <= 0.0 {
                self.dismiss();
            }
        }
        let a = self.rect.step(dt_secs);
        let b = self.opacity.step(dt_secs);
        a || b || self.remaining_secs.is_some()
    }

    /// Returns the current [`ToastState`].
    #[must_use]
    pub fn state(&self) -> ToastState {
        self.state
    }

    /// Returns `Some(LensSpec)` while visible (or fading out), `None` when completely hidden.
    #[must_use]
    pub fn lens_spec(&self) -> Option<LensSpec> {
        let op = self.opacity.value.clamp(0.0, 1.0);
        if op <= 0.002 {
            return None;
        }
        Some(LensSpec {
            x: self.rect.x.value,
            y: self.rect.y.value,
            width: self.rect.width.value.max(1.0),
            height: self.rect.height.value.max(1.0),
            corner_radius: self.rect.radius.value,
            opacity: op,
            refraction_boost: 1.4,
            rim_boost: 1.5,
            tint_rgba: [0.0, 0.0, 0.0, 0.0],
        })
    }

    fn centered_rect(&self, width: f32, height: f32) -> UiRect {
        let w = if width.is_finite() {
            width.max(32.0)
        } else {
            160.0
        };
        let h = if height.is_finite() {
            height.max(24.0)
        } else {
            36.0
        };
        UiRect::new(self.anchor_cx - 0.5 * w, self.anchor_y, w, h)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glass_toast_shows_expands_and_auto_dismisses() {
        let mut toast = GlassToast::new(240.0, 16.0);
        assert!(toast.lens_spec().is_none());

        toast.show_compact(180.0, 36.0, Some(0.5));
        assert_eq!(toast.state(), ToastState::Compact);
        for _ in 0..15 {
            toast.step(1.0 / 60.0);
        }
        assert!(toast.lens_spec().is_some());

        // Advance past auto-dismiss timer + fade out
        for _ in 0..90 {
            toast.step(1.0 / 60.0);
        }
        assert_eq!(toast.state(), ToastState::Hidden);
        assert!(toast.lens_spec().is_none());
    }
}
