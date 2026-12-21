//! Refractive liquid-glass micro-badge / notification counter pill with spring pop-in.

use crate::components::UiRect;
use crate::lens::LensSpec;
use crate::spring::Spring1D;

/// Small refractive glass counter pill (e.g. unread badge on a dock icon or sidebar monogram).
#[derive(Debug, Clone)]
pub struct GlassBadge {
    anchor_right: f32,
    anchor_top: f32,
    height: f32,
    count: u32,
    scale: Spring1D,
}

impl GlassBadge {
    /// Creates a badge anchored at `(anchor_right, anchor_top)` with pill height `height`.
    #[must_use]
    pub fn new(anchor_right: f32, anchor_top: f32, height: f32) -> Self {
        let h = if height.is_finite() {
            height.clamp(12.0, 48.0)
        } else {
            18.0
        };
        Self {
            anchor_right: if anchor_right.is_finite() {
                anchor_right
            } else {
                0.0
            },
            anchor_top: if anchor_top.is_finite() {
                anchor_top
            } else {
                0.0
            },
            height: h,
            count: 0,
            scale: Spring1D::new(0.0, 28.0),
        }
    }

    /// Updates the badge count (`0` hides the badge smoothly; `> 0` pops it in).
    pub fn set_count(&mut self, count: u32) {
        self.count = count;
        self.scale.set_target(if count > 0 { 1.0 } else { 0.0 });
    }

    /// Advances the pop-in spring by `dt_secs`. Returns `true` while animating.
    pub fn step(&mut self, dt_secs: f32) -> bool {
        self.scale.step(dt_secs)
    }

    /// Returns the current badge count.
    #[must_use]
    pub fn count(&self) -> u32 {
        self.count
    }

    /// Returns `Some(LensSpec)` while visible (or animating out).
    #[must_use]
    pub fn lens_spec(&self) -> Option<LensSpec> {
        let s = self.scale.value.clamp(0.0, 1.2);
        if s <= 0.01 {
            return None;
        }
        let digits = match self.count {
            0..=9 => 1.0,
            10..=99 => 1.45,
            _ => 1.85,
        };
        let w = self.height * digits;
        let base = UiRect::new(self.anchor_right - w, self.anchor_top, w, self.height);
        let scaled = base.scaled_centered(s);
        Some(LensSpec {
            x: scaled.x,
            y: scaled.y,
            width: scaled.width.max(1.0),
            height: scaled.height.max(1.0),
            corner_radius: 0.5 * scaled.height.min(scaled.width),
            opacity: s.min(1.0),
            refraction_boost: 1.4,
            rim_boost: 1.6,
            tint_rgba: [0.0, 0.0, 0.0, 0.0],
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glass_badge_pops_in_and_widens_for_multi_digit_counts() {
        let mut badge = GlassBadge::new(100.0, 10.0, 18.0);
        assert!(badge.lens_spec().is_none());

        badge.set_count(3);
        for _ in 0..60 {
            badge.step(1.0 / 60.0);
        }
        let w1 = badge.lens_spec().expect("visible").width;

        badge.set_count(120);
        let w2 = badge.lens_spec().expect("visible").width;
        assert!(w2 > w1 * 1.5);

        badge.set_count(0);
        for _ in 0..60 {
            badge.step(1.0 / 60.0);
        }
        assert!(badge.lens_spec().is_none());
    }
}
