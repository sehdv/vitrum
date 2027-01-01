//! Textured glass: the relief pattern a look carries and its GPU bounds.

use crate::components::finite_or;

/// Relief pattern pressed into the glass.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GlassPattern {
    /// Flat glass without relief.
    #[default]
    Smooth,
    /// Parallel concave channels.
    Fluted,
    /// Parallel convex rods.
    Reeded,
    /// Rods crossing on both axes.
    CrossReeded,
    /// Sharp-edged parallel ridges.
    Prismatic,
    /// Ridges crossing into diamonds.
    Diamond,
    /// Irregular concave dents.
    Hammered,
    /// Irregular convex bumps.
    Pebbled,
    /// Flat glass with scattered bubbles.
    Seeded,
    /// Streaks of running water.
    Rain,
    /// Uneven, hand-drawn waviness.
    Antique,
}

impl GlassPattern {
    /// Every pattern, ordered by [`id`](Self::id).
    pub const ALL: [Self; 11] = [
        Self::Smooth,
        Self::Fluted,
        Self::Reeded,
        Self::CrossReeded,
        Self::Prismatic,
        Self::Diamond,
        Self::Hammered,
        Self::Pebbled,
        Self::Seeded,
        Self::Rain,
        Self::Antique,
    ];

    /// Number of the pattern, shared with the shader.
    #[must_use]
    pub const fn id(self) -> u32 {
        self as u32
    }

    /// Name in snake_case.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Smooth => "smooth",
            Self::Fluted => "fluted",
            Self::Reeded => "reeded",
            Self::CrossReeded => "cross_reeded",
            Self::Prismatic => "prismatic",
            Self::Diamond => "diamond",
            Self::Hammered => "hammered",
            Self::Pebbled => "pebbled",
            Self::Seeded => "seeded",
            Self::Rain => "rain",
            Self::Antique => "antique",
        }
    }

    /// Parses a [`name`](Self::name), with or without its underscores, ignoring ASCII case.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|p| {
            name.eq_ignore_ascii_case(p.name())
                || name.eq_ignore_ascii_case(&p.name().replace('_', ""))
        })
    }
}

/// Relief of a glass surface. Fields are unchecked; [`to_gpu`](Self::to_gpu) bounds them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SurfaceRelief {
    /// Pattern pressed into the surface.
    pub pattern: GlassPattern,
    /// Size of one pattern period in physical pixels (`4..=400`).
    pub scale_px: f32,
    /// Relief strength (`0.0` = flat, `1.0` = maximum).
    pub depth: f32,
    /// Rotation of the pattern in degrees.
    pub angle_deg: f32,
}

impl SurfaceRelief {
    /// Flat glass.
    pub const SMOOTH: Self = Self::new(GlassPattern::Smooth, 24.0, 0.0, 0.0);

    /// Builds a relief from raw values.
    #[must_use]
    pub const fn new(pattern: GlassPattern, scale_px: f32, depth: f32, angle_deg: f32) -> Self {
        Self {
            pattern,
            scale_px,
            depth,
            angle_deg,
        }
    }

    /// Bounded shader values: `[pattern id, scale in px, depth, angle in radians]`.
    ///
    /// Flat glass always gives the same values, whatever its other fields hold.
    #[must_use]
    pub fn to_gpu(self) -> [f32; 4] {
        let depth = finite_or(self.depth, 0.0).clamp(0.0, 1.0);
        if self.pattern == GlassPattern::Smooth || depth == 0.0 {
            return [0.0, Self::SMOOTH.scale_px, 0.0, 0.0];
        }
        let scale = finite_or(self.scale_px, Self::SMOOTH.scale_px).clamp(4.0, 400.0);
        let mut angle = finite_or(self.angle_deg, 0.0).rem_euclid(360.0);
        // `rem_euclid` rounds tiny negative angles up to 360 and can return -0.0.
        if angle >= 360.0 || angle == 0.0 {
            angle = 0.0;
        }
        [self.pattern.id() as f32, scale, depth, angle.to_radians()]
    }
}

impl Default for SurfaceRelief {
    fn default() -> Self {
        Self::SMOOTH
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_follow_all_and_names_round_trip() {
        for (index, pattern) in GlassPattern::ALL.into_iter().enumerate() {
            assert_eq!(pattern.id() as usize, index);
            assert_eq!(GlassPattern::from_name(pattern.name()), Some(pattern));
        }
        assert_eq!(GlassPattern::from_name("unknown"), None);
        assert_eq!(GlassPattern::from_name(""), None);
    }

    #[test]
    fn to_gpu_bounds_every_field() {
        let gpu = |s, d, a| SurfaceRelief::new(GlassPattern::Fluted, s, d, a).to_gpu();
        assert_eq!(gpu(1.0, 7.0, f32::NAN), [1.0, 4.0, 1.0, 0.0]);
        assert_eq!(gpu(f32::INFINITY, 0.5, -1e-10), [1.0, 24.0, 0.5, 0.0]);
        assert_eq!(
            gpu(1e9, 0.5, -270.0),
            [1.0, 400.0, 0.5, 90_f32.to_radians()]
        );
        assert_eq!(gpu(30.0, f32::NAN, 45.0), SurfaceRelief::SMOOTH.to_gpu());
    }
}
