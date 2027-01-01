//! Dual-thumb liquid-glass range slider (`[low..=high]`) with magnifying scrub thumbs.

use crate::components::{PointerEvent, UiRect, finite_or};
use crate::keybind::KeyCode;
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
    /// Thumb the keys act on: the last dragged or switched one.
    active: ActiveThumb,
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
            // Hit test, drag and lenses all read this one cleaned rectangle.
            track: UiRect::new(track.x, track.y, track.width, track.height),
            low: lo,
            high: hi,
            min_gap,
            dragging: None,
            active: ActiveThumb::Low,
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
                self.active = if d_low <= d_high {
                    ActiveThumb::Low
                } else {
                    ActiveThumb::High
                };
                self.dragging = Some(self.active);
                Some(self.apply_drag(self.active, t))
            }
            PointerEvent::Move { x, .. } => {
                let thumb = self.dragging?;
                let t = self.x_to_t(x)?;
                Some(self.apply_drag(thumb, t))
            }
            PointerEvent::Up { .. } | PointerEvent::Leave => {
                self.dragging = None;
                None
            }
        }
    }

    /// Moves the active thumb as on a slider, never past the other one; Enter or
    /// Space switches thumbs. Returns `Some((low, high))` when the range changes.
    pub fn on_key(&mut self, key: KeyCode) -> Option<(f32, f32)> {
        let value = match self.active {
            ActiveThumb::Low => self.low,
            ActiveThumb::High => self.high,
        };
        let target = match key {
            KeyCode::Right | KeyCode::Up => value + 0.01,
            KeyCode::Left | KeyCode::Down => value - 0.01,
            KeyCode::PageUp => value + 0.1,
            KeyCode::PageDown => value - 0.1,
            KeyCode::Home => 0.0,
            KeyCode::End => 1.0,
            KeyCode::Enter | KeyCode::Space => {
                self.active = match self.active {
                    ActiveThumb::Low => ActiveThumb::High,
                    ActiveThumb::High => ActiveThumb::Low,
                };
                return None;
            }
            _ => return None,
        };
        // Repeated steps round: a hair short of an end of the track is the end.
        let target = if target < 1e-6 {
            0.0
        } else if target > 1.0 - 1e-6 {
            1.0
        } else {
            target
        };
        // A thumb a hair off the other thumb's limit is at it: no change.
        if (self.clamp_thumb(self.active, target) - value).abs() < 1e-6 {
            return None;
        }
        Some(self.apply_drag(self.active, target))
    }

    /// Returns the thumb the keys act on: `0` lower, `1` upper.
    #[must_use]
    pub fn active_thumb(&self) -> usize {
        match self.active {
            ActiveThumb::Low => 0,
            ActiveThumb::High => 1,
        }
    }

    /// Advances both thumb springs by `dt_secs`. Returns `true` while moving.
    pub fn step(&mut self, dt_secs: f32) -> bool {
        let a = self.low_spring.step(dt_secs);
        let b = self.high_spring.step(dt_secs);
        a || b
    }

    /// Returns the smallest distance between the handles, on the `[0, 1]` track.
    #[must_use]
    pub fn min_gap(&self) -> f32 {
        self.min_gap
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

    fn clamp_thumb(&self, thumb: ActiveThumb, t: f32) -> f32 {
        match thumb {
            ActiveThumb::Low => t.clamp(0.0, (self.high - self.min_gap).max(0.0)),
            ActiveThumb::High => t.clamp((self.low + self.min_gap).min(1.0), 1.0),
        }
    }

    fn apply_drag(&mut self, thumb: ActiveThumb, t: f32) -> (f32, f32) {
        let value = self.clamp_thumb(thumb, t);
        match thumb {
            ActiveThumb::Low => {
                self.low = value;
                self.low_spring.set_target(value);
            }
            ActiveThumb::High => {
                self.high = value;
                self.high_spring.set_target(value);
            }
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
