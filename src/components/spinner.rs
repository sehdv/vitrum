//! Liquid glass loading spinner: three drops running round a circle.

use std::f64::consts::TAU;

use crate::components::UiRect;
use crate::lens::LensSpec;
use crate::spring::Spring1D;

/// Seconds per turn.
const PERIOD: f64 = 1.1;

/// Glass spinner that shows work is going on.
#[derive(Debug, Clone)]
pub struct GlassSpinner {
    bounds: UiRect,
    active: bool,
    /// Part of the current turn (`0.0..1.0`), `f64` so it does not drift.
    phase: f64,
    fade: Spring1D,
}

impl GlassSpinner {
    /// Creates an inactive, hidden spinner; call [`Self::set_active`] to show it.
    #[must_use]
    pub fn new(bounds: UiRect) -> Self {
        Self {
            // The fields of `UiRect` are public, so a literal can hold NaN.
            bounds: UiRect::new(bounds.x, bounds.y, bounds.width, bounds.height),
            active: false,
            phase: 0.0,
            fade: Spring1D::new(0.0, 40.0),
        }
    }

    /// Fades the spinner in or out.
    pub fn set_active(&mut self, active: bool) {
        self.active = active;
        self.fade.set_target(if active { 1.0 } else { 0.0 });
        // `step` will not run a settled fade, so leave no faint drop behind.
        if !active && self.fade.is_settled() {
            self.fade.snap(0.0);
        }
    }

    /// Whether [`Self::set_active`] last asked for the spinner to show, also
    /// while it still fades.
    #[must_use]
    pub fn is_active(&self) -> bool {
        self.active
    }

    /// Advances the drops and the fade by `dt_secs`. Returns `true` while the
    /// spinner is active or still fading out.
    pub fn step(&mut self, dt_secs: f32) -> bool {
        let running = self.active || !self.fade.is_settled();
        if !running || !dt_secs.is_finite() || dt_secs <= 0.0 {
            return running;
        }
        self.phase = (self.phase + f64::from(dt_secs) / PERIOD).rem_euclid(1.0);
        self.fade.step(dt_secs) || self.active
    }

    /// Opacity of the drops (`0.0` = hidden).
    #[must_use]
    pub fn opacity(&self) -> f32 {
        self.fade.value.clamp(0.0, 1.0)
    }

    /// Produces the three drop lenses, inside the bounds.
    #[must_use]
    pub fn lenses(&self) -> [LensSpec; 3] {
        let side = self.bounds.width.min(self.bounds.height);
        let size = 0.25 * side;
        let radius = 0.5 * (side - size);
        let [cx, cy] = self.bounds.center();
        // Gap between neighbouring drops, in thirds of a turn: 0.45 to 1.0.
        let gap = 0.725 - 0.275 * (TAU * self.phase).cos();
        [1.0, 0.0, -1.0].map(|offset| {
            let (sin, cos) = (TAU * (self.phase + offset * gap / 3.0)).sin_cos();
            let x = cx + radius * cos as f32 - 0.5 * size;
            let y = cy + radius * sin as f32 - 0.5 * size;
            let mut lens = LensSpec::capsule(x, y, size, size);
            // `capsule` forces at least 1 px, which would leave tiny bounds.
            lens.width = size;
            lens.height = size;
            lens.corner_radius = 0.5 * size;
            lens.opacity = self.opacity();
            lens
        })
    }
}
