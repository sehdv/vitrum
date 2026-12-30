//! Smooth critically-damped interpolation between [`LookParams`] presets.

use crate::look::{LookParams, ToneMode};
use crate::spring::Spring1D;

/// Smoothly interpolates between two [`LookParams`] configurations using a critically-damped spring.
#[derive(Debug, Clone)]
pub struct LookTransition {
    from: LookParams,
    to: LookParams,
    progress: Spring1D,
}

impl LookTransition {
    /// Creates a settled transition at `initial`.
    #[must_use]
    pub fn new(initial: LookParams) -> Self {
        Self {
            from: initial,
            to: initial,
            progress: Spring1D::new(1.0, 18.0),
        }
    }

    /// Starts a smooth transition from the current interpolated look to `target`.
    pub fn transition_to(&mut self, target: LookParams) {
        if self.to == target {
            return;
        }
        self.from = self.current();
        self.to = target;
        self.progress.snap(0.0);
        self.progress.set_target(1.0);
    }

    /// Advances the transition by `dt_secs`. Returns `true` while still transitioning.
    pub fn step(&mut self, dt_secs: f32) -> bool {
        self.progress.step(dt_secs)
    }

    /// Returns `true` while transitioning between looks.
    #[must_use]
    pub fn is_active(&self) -> bool {
        !self.progress.is_settled()
    }

    /// Evaluates the current interpolated [`LookParams`].
    #[must_use]
    pub fn current(&self) -> LookParams {
        let t = self.progress.value.clamp(0.0, 1.0);
        if t >= 0.999 {
            return self.to;
        }
        let lerp = |a: f32, b: f32| a + (b - a) * t;
        let tint_color = match (self.from.tint_color, self.to.tint_color) {
            (Some(a), Some(b)) => Some([lerp(a[0], b[0]), lerp(a[1], b[1]), lerp(a[2], b[2])]),
            (None, Some(b)) if t > 0.5 => Some(b),
            (Some(a), None) if t < 0.5 => Some(a),
            _ => None,
        };
        let tone = if t < 0.5 {
            self.from.tone
        } else {
            self.to.tone
        };
        LookParams {
            frost: lerp(self.from.frost, self.to.frost),
            tint: lerp(self.from.tint, self.to.tint),
            refraction: lerp(self.from.refraction, self.to.refraction),
            dispersion: lerp(self.from.dispersion, self.to.dispersion),
            saturation: lerp(self.from.saturation, self.to.saturation),
            rim_light: lerp(self.from.rim_light, self.to.rim_light),
            grain: lerp(self.from.grain, self.to.grain),
            tint_color,
            tone,
            surface: self.to.surface,
        }
    }

    /// Returns the target tone mode.
    #[must_use]
    pub fn target_tone(&self) -> ToneMode {
        self.to.tone
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::look::GlassPreset;

    #[test]
    fn look_transition_interpolates_smoothly_from_liquid_to_frosted() {
        let liquid = LookParams::from_preset(GlassPreset::Liquid);
        let frosted = LookParams::from_preset(GlassPreset::Frosted);
        let mut tr = LookTransition::new(liquid);
        assert!(!tr.is_active());

        tr.transition_to(frosted);
        assert!(tr.is_active());

        tr.step(0.05);
        let mid = tr.current();
        assert!(mid.frost > liquid.frost && mid.frost < frosted.frost);

        for _ in 0..120 {
            tr.step(1.0 / 60.0);
        }
        assert!(!tr.is_active());
        assert_eq!(tr.current(), frosted);
    }
}
