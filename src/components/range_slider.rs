//! Dual-thumb liquid-glass range slider (`[low..=high]`) with magnifying scrub thumbs.

use crate::components::{PointerEvent, UiRect, finite_or};
use crate::lens::LensSpec;
use crate::spring::Spring1D;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ActiveThumb {
    Low,
    High,
}

/// Interactive dual-thumb range slider with independent spring-animated magnifying lenses.
#[derive(Debug, Clone)]
pub struct GlassRangeSlider {
    track: UiRect,
    low: f32,
    high: f32,
    min_gap: f32,
    dragging: Option<ActiveThumb>,
    low_spring: Spring1D,
    high_spring: Spring1D,
}

impl GlassRangeSlider {
    /// Creates a range slider along `track` with normalized initial `[low, high]` in `[0, 1]`.
    #[must_use]
    pub fn new(track: UiRect, low: f32, high: f32, min_gap: f32) -> Self {
        let min_gap = finite_or(min_gap, 0.05).clamp(0.0, 0.9);
        let a = finite_or(low, 0.2).clamp(0.0, 1.0);
        let b = finite_or(high, 0.8).clamp(0.0, 1.0);
        let (raw_lo, hi) = if a <= b { (a, b) } else { (b, a) };
        let lo = raw_lo.min(1.0 - min_gap);
        let hi = hi.max(lo + min_gap).min(1.0);
        Self {
            track,
            low: lo,
            high: hi,
            min_gap,
            dragging: None,
            low_spring: Spring1D::new(lo, 30.0),
            high_spring: Spring1D::new(hi, 30.0),
        }
    }

    /// Processes pointer drag events. Returns `Some((low, high))` when the range changes.
    pub fn on_pointer(&mut self, event: PointerEvent) -> Option<(f32, f32)> {
        match event {
            PointerEvent::Down { x, y } => {
                if !self.hit_track(x, y) {
                    return None;
                }
                let t = self.x_to_t(x)?;
                let d_low = (t - self.low).abs();
                let d_high = (t - self.high).abs();
                self.dragging = Some(if d_low <= d_high {
                    ActiveThumb::Low
                } else {
                    ActiveThumb::High
                });
                Some(self.apply_drag(t))
            }
            PointerEvent::Move { x, .. } => {
                self.dragging?;
                let t = self.x_to_t(x)?;
                Some(self.apply_drag(t))
            }
            PointerEvent::Up { .. } | PointerEvent::Leave => {
                self.dragging = None;
                None
            }
        }
    }

    /// Advances both thumb springs by `dt_secs`. Returns `true` while moving.
    pub fn step(&mut self, dt_secs: f32) -> bool {
        let a = self.low_spring.step(dt_secs);
        let b = self.high_spring.step(dt_secs);
        a || b
    }

    /// Returns the current normalized `(low, high)` range.
    #[must_use]
    pub fn range(&self) -> (f32, f32) {
        (self.low, self.high)
    }

    /// Emits `[low_thumb_lens, high_thumb_lens]` for the GPU shader.
    #[must_use]
    pub fn thumb_lenses(&self) -> [LensSpec; 2] {
        [
            self.make_lens(
                self.low_spring.value,
                self.dragging == Some(ActiveThumb::Low),
            ),
            self.make_lens(
                self.high_spring.value,
                self.dragging == Some(ActiveThumb::High),
            ),
        ]
    }

    fn apply_drag(&mut self, t: f32) -> (f32, f32) {
        match self.dragging {
            Some(ActiveThumb::Low) => {
                self.low = t.clamp(0.0, (self.high - self.min_gap).max(0.0));
                self.low_spring.set_target(self.low);
            }
            Some(ActiveThumb::High) => {
                self.high = t.clamp((self.low + self.min_gap).min(1.0), 1.0);
                self.high_spring.set_target(self.high);
            }
            None => {}
        }
        (self.low, self.high)
    }

    fn make_lens(&self, t: f32, active: bool) -> LensSpec {
        let d = if active { 26.0 } else { 20.0 };
        let cx = self.track.x + t.clamp(0.0, 1.0) * self.track.width;
        let cy = self.track.y + 0.5 * self.track.height;
        LensSpec {
            x: cx - 0.5 * d,
            y: cy - 0.5 * d,
            width: d,
            height: d,
            corner_radius: 0.5 * d,
            opacity: 1.0,
            refraction_boost: if active { 1.75 } else { 1.3 },
            rim_boost: if active { 1.8 } else { 1.35 },
            tint_rgba: [0.0, 0.0, 0.0, 0.0],
        }
    }

    fn x_to_t(&self, x: f32) -> Option<f32> {
        if !x.is_finite() || self.track.width <= 0.0 {
            return None;
        }
        Some(((x - self.track.x) / self.track.width).clamp(0.0, 1.0))
    }

    fn hit_track(&self, x: f32, y: f32) -> bool {
        let pad = 12.0;
        UiRect::new(
            self.track.x - pad,
            self.track.y - pad,
            self.track.width + 2.0 * pad,
            self.track.height + 2.0 * pad,
        )
        .hit_test(x, y, 8.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn range_slider_drags_thumbs_and_enforces_min_gap() {
        let mut s = GlassRangeSlider::new(UiRect::new(0.0, 10.0, 200.0, 8.0), 0.2, 0.8, 0.1);
        assert_eq!(s.range(), (0.2, 0.8));

        // Drag low thumb past high -> clamped to high - min_gap (0.7)
        s.on_pointer(PointerEvent::Down { x: 40.0, y: 14.0 });
        let (lo, hi) = s
            .on_pointer(PointerEvent::Move { x: 190.0, y: 14.0 })
            .unwrap();
        assert!((lo - 0.7).abs() < 1e-4);
        assert!((hi - 0.8).abs() < 1e-4);

        s.step(0.15);
        let [l0, l1] = s.thumb_lenses();
        assert!(l0.x < l1.x);
    }

    #[test]
    fn range_slider_enforces_min_gap_when_initialized_near_upper_bound() {
        let s = GlassRangeSlider::new(UiRect::new(0.0, 10.0, 200.0, 8.0), 0.96, 0.99, 0.1);
        let (lo, hi) = s.range();
        assert!((hi - lo) >= 0.1 - 1e-5);
        assert!((hi - 1.0).abs() < 1e-5);
    }
}
