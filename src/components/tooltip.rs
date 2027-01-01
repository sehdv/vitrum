//! Viewport-clamped floating liquid-glass tooltip pill with spring fade-in.

use crate::components::{UiRect, finite_or};
use crate::lens::LensSpec;
use crate::spring::Spring1D;

/// Floating liquid-glass tooltip that positions itself above or below an anchor rect
/// while staying cleanly inside the host window bounds.
#[derive(Debug, Clone)]
pub struct GlassTooltip {
    bounds: UiRect,
    visible: bool,
    opacity: Spring1D,
}

impl GlassTooltip {
    /// Creates a hidden tooltip.
    #[must_use]
    pub fn new() -> Self {
        Self {
            bounds: UiRect::new(0.0, 0.0, 1.0, 1.0),
            visible: false,
            opacity: Spring1D::new(0.0, 30.0),
        }
    }

    /// Shows the tooltip centered above `anchor` (flipping below if near the top edge)
    /// and clamped inside `viewport`.
    pub fn show_for_anchor(
        &mut self,
        anchor: UiRect,
        tooltip_w: f32,
        tooltip_h: f32,
        viewport: UiRect,
        gap: f32,
    ) {
        // The fields are public: clean them, or a NaN reaches `clamp` as a bound and panics.
        let [anchor, viewport] =
            [anchor, viewport].map(|r| UiRect::new(r.x, r.y, r.width, r.height));
        let w = finite_or(tooltip_w, 80.0).max(16.0);
        let h = finite_or(tooltip_h, 28.0).max(16.0);
        let gap = finite_or(gap, 8.0).max(0.0);

        let ideal_x = anchor.center()[0] - 0.5 * w;
        let max_x = (viewport.x + viewport.width - w).max(viewport.x);
        let x = ideal_x.clamp(viewport.x, max_x);

        let above_y = anchor.y - gap - h;
        let below_y = anchor.y + anchor.height + gap;
        let max_y = (viewport.y + viewport.height - h).max(viewport.y);
        let y = if above_y >= viewport.y {
            above_y.clamp(viewport.y, max_y)
        } else {
            below_y.clamp(viewport.y, max_y)
        };

        self.bounds = UiRect::new(x, y, w, h);
        self.visible = true;
        self.opacity.set_target(1.0);
    }

    /// Hides the tooltip smoothly.
    pub fn hide(&mut self) {
        self.visible = false;
        self.opacity.set_target(0.0);
    }

    /// Advances the fade spring by `dt_secs`. Returns `true` while animating.
    pub fn step(&mut self, dt_secs: f32) -> bool {
        self.opacity.step(dt_secs)
    }

    /// Returns whether the tooltip was last asked to show, not how far it has faded.
    #[must_use]
    pub fn is_visible(&self) -> bool {
        self.visible
    }

    /// Returns the positioned tooltip rect.
    #[must_use]
    pub fn bounds(&self) -> UiRect {
        self.bounds
    }

    /// Returns `Some(LensSpec)` while visible or fading out.
    #[must_use]
    pub fn lens_spec(&self) -> Option<LensSpec> {
        let op = self.opacity.value.clamp(0.0, 1.0);
        if op <= 0.002 {
            return None;
        }
        Some(LensSpec {
            x: self.bounds.x,
            y: self.bounds.y,
            width: self.bounds.width,
            height: self.bounds.height,
            corner_radius: 0.5 * self.bounds.height.min(self.bounds.width),
            opacity: op,
            refraction_boost: 1.3,
            rim_boost: 1.45,
            tint_rgba: [0.0, 0.0, 0.0, 0.0],
        })
    }
}

impl Default for GlassTooltip {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tooltip_flips_below_near_top_edge_and_clamps_horizontally() {
        let mut tip = GlassTooltip::new();
        let viewport = UiRect::new(0.0, 0.0, 400.0, 300.0);
        let top_left_anchor = UiRect::new(4.0, 6.0, 32.0, 24.0);
        tip.show_for_anchor(top_left_anchor, 120.0, 28.0, viewport, 8.0);

        assert!(tip.bounds().x >= 0.0);
        assert!(tip.bounds().y >= 30.0, "should flip below top-edge anchor");
        for _ in 0..60 {
            tip.step(1.0 / 60.0);
        }
        assert!(tip.lens_spec().is_some());
    }

    #[test]
    fn tooltip_clamps_bottom_edge_anchor_inside_viewport() {
        let mut tip = GlassTooltip::new();
        let viewport = UiRect::new(0.0, 0.0, 400.0, 300.0);
        tip.show_for_anchor(
            UiRect::new(100.0, 340.0, 40.0, 20.0),
            120.0,
            28.0,
            viewport,
            8.0,
        );
        assert!(tip.bounds().y + tip.bounds().height <= 300.0);
    }
}
