//! Liquid-glass capsule progress bar supporting spring-smoothed determinate progress
//! and continuous indeterminate shimmer sweeps.

use crate::components::UiRect;
use crate::lens::LensSpec;
use crate::spring::Spring1D;

/// Progress bar mode.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ProgressMode {
    Determinate(f32),
    Indeterminate,
}

/// Liquid-glass progress indicator emitting a refractive fill or sweeping shimmer lens.
#[derive(Debug, Clone)]
pub struct GlassProgress {
    bounds: UiRect,
    mode: ProgressMode,
    fill: Spring1D,
    phase: f32,
}

impl GlassProgress {
    /// Creates a determinate progress bar at `bounds` with initial progress (`0.0..=1.0`).
    #[must_use]
    pub fn new(bounds: UiRect, initial: f32) -> Self {
        let p = if initial.is_finite() {
            initial.clamp(0.0, 1.0)
        } else {
            0.0
        };
        Self {
            bounds,
            mode: ProgressMode::Determinate(p),
            fill: Spring1D::new(p, 18.0),
            phase: 0.0,
        }
    }

    /// Updates progress value (`0.0..=1.0`) and switches to determinate mode.
    pub fn set_progress(&mut self, value: f32) {
        if value.is_finite() {
            let v = value.clamp(0.0, 1.0);
            self.mode = ProgressMode::Determinate(v);
            self.fill.set_target(v);
        }
    }

    /// Switches to continuous indeterminate shimmer mode.
    pub fn set_indeterminate(&mut self) {
        self.mode = ProgressMode::Indeterminate;
    }

    /// Returns the mode last set; a determinate value is the target, not the animated fill.
    #[must_use]
    pub fn mode(&self) -> ProgressMode {
        self.mode
    }

    /// Advances spring or shimmer sweep by `dt_secs`. Returns `true` while animating.
    pub fn step(&mut self, dt_secs: f32) -> bool {
        match self.mode {
            ProgressMode::Determinate(_) => self.fill.step(dt_secs),
            ProgressMode::Indeterminate => {
                if dt_secs.is_finite() && dt_secs > 0.0 {
                    self.phase = (self.phase + dt_secs * 0.85).fract();
                }
                true
            }
        }
    }

    /// Returns the GPU-ready [`LensSpec`] for the refractive progress bar fill / sweep.
    #[must_use]
    pub fn fill_lens(&self) -> Option<LensSpec> {
        let h = self.bounds.height.max(4.0);
        match self.mode {
            ProgressMode::Determinate(_) => {
                let f = self.fill.value.clamp(0.0, 1.0);
                let w = self.bounds.width * f;
                if w < 2.0 {
                    return None;
                }
                Some(LensSpec {
                    x: self.bounds.x,
                    y: self.bounds.y,
                    width: w,
                    height: h,
                    corner_radius: 0.5 * h.min(w),
                    opacity: 1.0,
                    refraction_boost: 1.35,
                    rim_boost: 1.45,
                    tint_rgba: [0.0, 0.0, 0.0, 0.0],
                })
            }
            ProgressMode::Indeterminate => {
                let seg_w = (self.bounds.width * 0.32).max(h);
                let travel = (self.bounds.width - seg_w).max(0.0);
                // Smooth ping-pong sweep.
                let ping = 0.5 - 0.5 * (self.phase * std::f32::consts::TAU).cos();
                Some(LensSpec {
                    x: self.bounds.x + travel * ping,
                    y: self.bounds.y,
                    width: seg_w,
                    height: h,
                    corner_radius: 0.5 * h,
                    opacity: 0.95,
                    refraction_boost: 1.5,
                    rim_boost: 1.6,
                    tint_rgba: [0.0, 0.0, 0.0, 0.0],
                })
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glass_progress_animates_determinate_fill_and_indeterminate_sweep() {
        let mut bar = GlassProgress::new(UiRect::new(0.0, 0.0, 200.0, 12.0), 0.0);
        assert!(bar.fill_lens().is_none());

        bar.set_progress(0.5);
        for _ in 0..90 {
            bar.step(1.0 / 60.0);
        }
        let w = bar.fill_lens().expect("half filled").width;
        assert!((w - 100.0).abs() < 1.0);

        bar.set_indeterminate();
        let x0 = bar.fill_lens().expect("sweep").x;
        bar.step(0.4);
        let x1 = bar.fill_lens().expect("sweep moved").x;
        assert!((x1 - x0).abs() > 10.0);
    }
}
