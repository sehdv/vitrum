//! Quality tiers balancing GPU fill-rate speed vs. maximum optical pyramid fidelity.

/// Rendering quality tier controlling blur pyramid resolution and maximum Kawase pass depth.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum QualityTier {
    /// Half-resolution blur pyramid (`0.5x`) and max 2 passes — lowest GPU cost for batteries/high-Hz.
    Performance,
    /// Three-quarter-resolution blur pyramid (`0.75x`) and max 4 passes — crisp & fast default.
    #[default]
    Balanced,
    /// Full native-resolution blur pyramid (`1.0x`) and max 5 passes — maximum creaminess & precision.
    Ultra,
}

impl QualityTier {
    /// Linear resolution multiplier applied to the blur pyramid input surface.
    #[must_use]
    pub const fn blur_scale(self) -> f32 {
        match self {
            Self::Performance => 0.50,
            Self::Balanced => 0.75,
            Self::Ultra => 1.00,
        }
    }

    /// Maximum Dual-Kawase downsample/upsample pyramid depth allowed at this tier.
    #[must_use]
    pub const fn max_blur_passes(self) -> usize {
        match self {
            Self::Performance => 2,
            Self::Balanced => 4,
            Self::Ultra => 5,
        }
    }

    /// Clamps a desired pass count from `LookParams` into this quality tier's ceiling.
    #[must_use]
    pub fn clamp_passes(self, desired: usize) -> usize {
        if desired == 0 {
            0
        } else {
            desired.min(self.max_blur_passes())
        }
    }
}

/// Computes the scaled blur base dimensions (`>= 2x2`) for `(win_w, win_h)` at `tier`.
#[must_use]
pub fn scaled_blur_dimensions(win_w: u32, win_h: u32, tier: QualityTier) -> (u32, u32) {
    let s = tier.blur_scale();
    let w = ((win_w.max(1) as f32) * s).round().max(2.0) as u32;
    let h = ((win_h.max(1) as f32) * s).round().max(2.0) as u32;
    (w, h)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quality_tiers_scale_dimensions_and_cap_passes() {
        assert_eq!(
            scaled_blur_dimensions(1280, 720, QualityTier::Performance),
            (640, 360)
        );
        assert_eq!(
            scaled_blur_dimensions(1280, 720, QualityTier::Balanced),
            (960, 540)
        );
        assert_eq!(
            scaled_blur_dimensions(1280, 720, QualityTier::Ultra),
            (1280, 720)
        );
        assert_eq!(QualityTier::Performance.clamp_passes(5), 2);
        assert_eq!(QualityTier::Performance.clamp_passes(0), 0);
        assert_eq!(
            scaled_blur_dimensions(0, 0, QualityTier::Performance),
            (2, 2)
        );
    }
}
