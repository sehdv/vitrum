//! Smooth critically-damped interpolation between [`LookParams`] presets.

use crate::components::finite_or;
use crate::look::{LookParams, ToneMode};
use crate::spring::Spring1D;
use crate::surface::{GlassPattern, SurfaceRelief};

/// The relief with [`SurfaceRelief::to_gpu`]'s fallbacks and bounds, so it can be interpolated.
fn bounded(r: SurfaceRelief) -> SurfaceRelief {
    let depth = match r.pattern {
        GlassPattern::Smooth => 0.0,
        _ => finite_or(r.depth, 0.0).clamp(0.0, 1.0),
    };
    SurfaceRelief {
        pattern: r.pattern,
        scale_px: finite_or(r.scale_px, SurfaceRelief::SMOOTH.scale_px).clamp(4.0, 400.0),
        depth,
        angle_deg: finite_or(r.angle_deg, 0.0).rem_euclid(360.0),
    }
}

/// Relief at progress `t`: one pattern glides, a flat side lets the other fade in or out over
/// the whole way, and two patterns swap at depth 0 halfway.
fn lerp_relief(from: SurfaceRelief, to: SurfaceRelief, t: f32) -> SurfaceRelief {
    let (a, b) = (bounded(from), bounded(to));
    let lerp = |x: f32, y: f32| x + (y - x) * t;
    if a.pattern == b.pattern {
        let mut turn = (b.angle_deg - a.angle_deg).rem_euclid(360.0);
        if turn > 180.0 {
            turn -= 360.0;
        }
        SurfaceRelief {
            pattern: a.pattern,
            scale_px: lerp(a.scale_px, b.scale_px),
            depth: lerp(a.depth, b.depth),
            angle_deg: a.angle_deg + turn * t,
        }
    } else if a.depth == 0.0 {
        SurfaceRelief {
            depth: b.depth * t,
            ..b
        }
    } else if b.depth == 0.0 {
        SurfaceRelief {
            depth: a.depth * (1.0 - t),
            ..a
        }
    } else if t < 0.5 {
        SurfaceRelief {
            depth: a.depth * (1.0 - 2.0 * t),
            ..a
        }
    } else {
        SurfaceRelief {
            depth: b.depth * (2.0 * t - 1.0),
            ..b
        }
    }
}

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
            surface: lerp_relief(self.from.surface, self.to.surface, t),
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
