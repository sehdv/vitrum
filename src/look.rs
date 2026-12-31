//! Optical look parameters, tone modes, and curated glass presets.

use crate::surface::{GlassPattern, SurfaceRelief};

/// Surface tone determining how tint and specular highlights adapt to the backdrop.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ToneMode {
    /// Deep dark-tinted glass suitable for dark UI surfaces.
    #[default]
    Dark,
    /// Bright, airy light-tinted glass (avoids opaque white washout).
    Light,
    /// Automatically blends between Dark and Light based on live backdrop luminance.
    Auto,
}

/// Curated glass presets covering crisp liquid refraction through creamy frosted surfaces.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GlassPreset {
    /// Crisp Apple-inspired liquid glass with clear center and refractive rim.
    #[default]
    Liquid,
    /// Creamy, diffused frosted glass with gentle rim refraction and micro-grain.
    Frosted,
    /// Ultra-transparent crystal glass with subtle edge sheen.
    Crystal,
    /// Deep dark obsidian glass for high-contrast terminals and editors.
    Obsidian,
    /// Balanced Windows-11-style translucent acrylic look.
    Acrylic,
    /// Soft light frosted glass tuned for readable dark text in Light Mode.
    LightFrost,
    /// Luminous spatial-OS crystal glass with crisp rim highlights and adaptive tone.
    VisionGlass,
    /// Ultra-dark smoky midnight glass optimized for OLED-like terminal clarity.
    MidnightSmoke,
    /// Cool emerald-cyan tinted iridescent aurora liquid glass.
    Aurora,
    /// Subtle warm amber frosted glass reducing harsh blue light glare.
    WarmAmber,
    /// Parallel concave channels that split the backdrop into vertical bands.
    Fluted,
    /// Narrow convex rods, like a reeded partition.
    Reeded,
    /// Rods crossing on both axes into a woven grid.
    CrossReeded,
    /// Sharp ridges with strong color fringes.
    Prismatic,
    /// Crossed ridges forming a diamond lattice.
    Diamond,
    /// Irregular dents of hand-hammered glass.
    Hammered,
    /// Small rounded bumps that soften what lies behind.
    Pebbled,
    /// Clear glass with scattered bubbles.
    Seeded,
    /// Streaks of running water on a clear pane.
    Rain,
    /// Pale green, hand-drawn glass with a slow waviness.
    Antique,
    /// Milky white, nearly opaque opaline glass.
    Opal,
    /// Soft blue-green frosted glass, weathered by the sea.
    SeaGlass,
    /// Saturated deep blue glass.
    Cobalt,
}

impl GlassPreset {
    /// Every preset, in declaration order.
    pub const ALL: [Self; 23] = [
        Self::Liquid,
        Self::Frosted,
        Self::Crystal,
        Self::Obsidian,
        Self::Acrylic,
        Self::LightFrost,
        Self::VisionGlass,
        Self::MidnightSmoke,
        Self::Aurora,
        Self::WarmAmber,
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
        Self::Opal,
        Self::SeaGlass,
        Self::Cobalt,
    ];
}

/// User-facing optical parameters controlling the glass shader.
///
/// All scalar intensities are normalized to `0.0..=1.0` unless noted otherwise;
/// non-finite values (`NaN`, `±Inf`) are sanitized before GPU upload.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LookParams {
    /// Diffusion / frost amount (`0.0` = sharp liquid, `1.0` = heavy creamy frost).
    pub frost: f32,
    /// Tint strength (`0.0` = clear, `1.0` = strong tone tint).
    pub tint: f32,
    /// Rim refraction intensity (`0.0` = flat, `1.0` = strong Snell bending).
    pub refraction: f32,
    /// RGB chromatic dispersion along the refracted bevel and the surface pattern (`0.0..=1.0`).
    pub dispersion: f32,
    /// Color saturation multiplier (`0.0` = grayscale, `1.0` = neutral, `2.0` = vivid).
    pub saturation: f32,
    /// Rim specular highlight intensity (`0.0..=1.0`).
    pub rim_light: f32,
    /// Subtle frosted micro-grain noise (`0.0..=1.0`, ideal around `0.03..=0.08` for frost).
    pub grain: f32,
    /// Optional RGB tint color override in linear-ish `0.0..=1.0` space.
    /// When `None`, derived smoothly from [`Self::tone`].
    pub tint_color: Option<[f32; 3]>,
    /// Dark, Light, or Auto backdrop-adaptive tone.
    pub tone: ToneMode,
    /// Relief pattern pressed into the glass.
    pub surface: SurfaceRelief,
}

impl Default for LookParams {
    fn default() -> Self {
        Self::from_preset(GlassPreset::Liquid)
    }
}

impl LookParams {
    /// Returns tuned parameters for a curated [`GlassPreset`].
    #[must_use]
    pub const fn from_preset(preset: GlassPreset) -> Self {
        match preset {
            GlassPreset::Liquid => Self {
                frost: 0.14,
                tint: 0.22,
                refraction: 0.72,
                dispersion: 0.42,
                saturation: 1.28,
                rim_light: 0.65,
                grain: 0.0,
                tint_color: None,
                tone: ToneMode::Dark,
                surface: SurfaceRelief::SMOOTH,
            },
            GlassPreset::Frosted => Self {
                frost: 0.72,
                tint: 0.32,
                refraction: 0.38,
                dispersion: 0.18,
                saturation: 1.18,
                rim_light: 0.48,
                grain: 0.04,
                tint_color: None,
                tone: ToneMode::Dark,
                surface: SurfaceRelief::SMOOTH,
            },
            GlassPreset::Crystal => Self {
                frost: 0.04,
                tint: 0.08,
                refraction: 0.85,
                dispersion: 0.55,
                saturation: 1.15,
                rim_light: 0.78,
                grain: 0.0,
                tint_color: None,
                tone: ToneMode::Auto,
                surface: SurfaceRelief::SMOOTH,
            },
            GlassPreset::Obsidian => Self {
                frost: 0.55,
                tint: 0.62,
                refraction: 0.30,
                dispersion: 0.12,
                saturation: 1.08,
                rim_light: 0.36,
                grain: 0.03,
                tint_color: Some([0.04, 0.05, 0.07]),
                tone: ToneMode::Dark,
                surface: SurfaceRelief::SMOOTH,
            },
            GlassPreset::Acrylic => Self {
                frost: 0.82,
                tint: 0.44,
                refraction: 0.12,
                dispersion: 0.04,
                saturation: 1.12,
                rim_light: 0.28,
                grain: 0.05,
                tint_color: None,
                tone: ToneMode::Dark,
                surface: SurfaceRelief::SMOOTH,
            },
            GlassPreset::LightFrost => Self {
                frost: 0.68,
                tint: 0.34,
                refraction: 0.42,
                dispersion: 0.22,
                saturation: 1.20,
                rim_light: 0.55,
                grain: 0.03,
                tint_color: None,
                tone: ToneMode::Light,
                surface: SurfaceRelief::SMOOTH,
            },
            GlassPreset::VisionGlass => Self {
                frost: 0.26,
                tint: 0.24,
                refraction: 0.78,
                dispersion: 0.48,
                saturation: 1.24,
                rim_light: 0.74,
                grain: 0.01,
                tint_color: None,
                tone: ToneMode::Auto,
                surface: SurfaceRelief::SMOOTH,
            },
            GlassPreset::MidnightSmoke => Self {
                frost: 0.48,
                tint: 0.72,
                refraction: 0.28,
                dispersion: 0.14,
                saturation: 1.06,
                rim_light: 0.34,
                grain: 0.03,
                tint_color: Some([0.03, 0.04, 0.06]),
                tone: ToneMode::Dark,
                surface: SurfaceRelief::SMOOTH,
            },
            GlassPreset::Aurora => Self {
                frost: 0.34,
                tint: 0.28,
                refraction: 0.68,
                dispersion: 0.58,
                saturation: 1.32,
                rim_light: 0.66,
                grain: 0.02,
                tint_color: Some([0.07, 0.22, 0.26]),
                tone: ToneMode::Dark,
                surface: SurfaceRelief::SMOOTH,
            },
            GlassPreset::WarmAmber => Self {
                frost: 0.62,
                tint: 0.34,
                refraction: 0.36,
                dispersion: 0.20,
                saturation: 1.14,
                rim_light: 0.46,
                grain: 0.04,
                tint_color: Some([0.22, 0.14, 0.07]),
                tone: ToneMode::Dark,
                surface: SurfaceRelief::SMOOTH,
            },
            GlassPreset::Fluted => Self {
                frost: 0.18,
                tint: 0.16,
                refraction: 0.60,
                dispersion: 0.20,
                saturation: 1.10,
                rim_light: 0.60,
                grain: 0.02,
                tint_color: None,
                tone: ToneMode::Auto,
                surface: SurfaceRelief::new(GlassPattern::Fluted, 28.0, 0.70, 0.0),
            },
            GlassPreset::Reeded => Self {
                frost: 0.10,
                tint: 0.14,
                refraction: 0.55,
                dispersion: 0.24,
                saturation: 1.10,
                rim_light: 0.65,
                grain: 0.02,
                tint_color: None,
                tone: ToneMode::Auto,
                surface: SurfaceRelief::new(GlassPattern::Reeded, 14.0, 0.65, 0.0),
            },
            GlassPreset::CrossReeded => Self {
                frost: 0.16,
                tint: 0.16,
                refraction: 0.50,
                dispersion: 0.18,
                saturation: 1.05,
                rim_light: 0.60,
                grain: 0.02,
                tint_color: None,
                tone: ToneMode::Auto,
                surface: SurfaceRelief::new(GlassPattern::CrossReeded, 18.0, 0.60, 0.0),
            },
            GlassPreset::Prismatic => Self {
                frost: 0.04,
                tint: 0.10,
                refraction: 0.70,
                dispersion: 0.60,
                saturation: 1.20,
                rim_light: 0.80,
                grain: 0.0,
                tint_color: None,
                tone: ToneMode::Auto,
                surface: SurfaceRelief::new(GlassPattern::Prismatic, 24.0, 0.60, 0.0),
            },
            GlassPreset::Diamond => Self {
                frost: 0.06,
                tint: 0.12,
                refraction: 0.62,
                dispersion: 0.36,
                saturation: 1.12,
                rim_light: 0.72,
                grain: 0.01,
                tint_color: None,
                tone: ToneMode::Auto,
                surface: SurfaceRelief::new(GlassPattern::Diamond, 32.0, 0.40, 0.0),
            },
            GlassPreset::Hammered => Self {
                frost: 0.14,
                tint: 0.18,
                refraction: 0.55,
                dispersion: 0.20,
                saturation: 1.08,
                rim_light: 0.62,
                grain: 0.02,
                tint_color: None,
                tone: ToneMode::Auto,
                surface: SurfaceRelief::new(GlassPattern::Hammered, 36.0, 0.60, 0.0),
            },
            GlassPreset::Pebbled => Self {
                frost: 0.28,
                tint: 0.22,
                refraction: 0.45,
                dispersion: 0.14,
                saturation: 1.05,
                rim_light: 0.52,
                grain: 0.03,
                tint_color: None,
                tone: ToneMode::Auto,
                surface: SurfaceRelief::new(GlassPattern::Pebbled, 14.0, 0.55, 0.0),
            },
            GlassPreset::Seeded => Self {
                frost: 0.04,
                tint: 0.10,
                refraction: 0.60,
                dispersion: 0.22,
                saturation: 1.06,
                rim_light: 0.62,
                grain: 0.01,
                tint_color: None,
                tone: ToneMode::Auto,
                surface: SurfaceRelief::new(GlassPattern::Seeded, 48.0, 0.70, 0.0),
            },
            GlassPreset::Rain => Self {
                frost: 0.12,
                tint: 0.16,
                refraction: 0.55,
                dispersion: 0.20,
                saturation: 1.08,
                rim_light: 0.60,
                grain: 0.02,
                tint_color: None,
                tone: ToneMode::Auto,
                surface: SurfaceRelief::new(GlassPattern::Rain, 26.0, 0.65, 0.0),
            },
            GlassPreset::Antique => Self {
                frost: 0.03,
                tint: 0.10,
                refraction: 0.50,
                dispersion: 0.16,
                saturation: 1.04,
                rim_light: 0.50,
                grain: 0.01,
                tint_color: Some([0.90, 0.95, 0.88]),
                tone: ToneMode::Auto,
                surface: SurfaceRelief::new(GlassPattern::Antique, 140.0, 0.45, 0.0),
            },
            GlassPreset::Opal => Self {
                frost: 0.90,
                tint: 0.46,
                refraction: 0.20,
                dispersion: 0.06,
                saturation: 0.90,
                rim_light: 0.48,
                grain: 0.03,
                tint_color: Some([0.96, 0.95, 0.97]),
                tone: ToneMode::Light,
                surface: SurfaceRelief::SMOOTH,
            },
            GlassPreset::SeaGlass => Self {
                frost: 0.66,
                tint: 0.50,
                refraction: 0.34,
                dispersion: 0.12,
                saturation: 1.05,
                rim_light: 0.44,
                grain: 0.05,
                tint_color: Some([0.42, 0.72, 0.66]),
                tone: ToneMode::Auto,
                surface: SurfaceRelief::SMOOTH,
            },
            GlassPreset::Cobalt => Self {
                frost: 0.10,
                tint: 0.58,
                refraction: 0.66,
                dispersion: 0.34,
                saturation: 1.30,
                rim_light: 0.66,
                grain: 0.01,
                tint_color: Some([0.02, 0.10, 0.52]),
                tone: ToneMode::Dark,
                surface: SurfaceRelief::SMOOTH,
            },
        }
    }

    /// Sanitizes all fields and resolves tone-adaptive tint color & Dual-Kawase blur parameters
    /// given the current backdrop luminance (`0.0..=1.0`).
    #[must_use]
    pub fn resolve(self, backdrop_luma: f32) -> ResolvedLook {
        let frost = clamp_finite(self.frost, 0.0, 1.0, 0.0);
        let tint = clamp_finite(self.tint, 0.0, 1.0, 0.0);
        let refraction = clamp_finite(self.refraction, 0.0, 1.0, 0.0);
        let dispersion = clamp_finite(self.dispersion, 0.0, 1.0, 0.0);
        let saturation = clamp_finite(self.saturation, 0.0, 2.0, 1.0);
        let rim_light = clamp_finite(self.rim_light, 0.0, 1.0, 0.0);
        let grain = clamp_finite(self.grain, 0.0, 0.25, 0.0);
        let luma = clamp_finite(backdrop_luma, 0.0, 1.0, 0.5);

        let light_weight = match self.tone {
            ToneMode::Dark => 0.0,
            ToneMode::Light => 1.0,
            ToneMode::Auto => ((luma - 0.35) / 0.30).clamp(0.0, 1.0),
        };

        // Balanced tint curves: dark mode uses deep slate-charcoal; light mode uses cool-white
        // capped at a translucent veil (max ~0.48 alpha) so underlying colors stay vibrant.
        let tint_rgb = match self.tint_color {
            Some([r, g, b]) => [
                clamp_finite(r, 0.0, 1.0, 0.5),
                clamp_finite(g, 0.0, 1.0, 0.5),
                clamp_finite(b, 0.0, 1.0, 0.5),
            ],
            None => {
                let dark = [0.06_f32, 0.07, 0.09];
                let light = [0.95_f32, 0.96, 0.98];
                [
                    lerp(dark[0], light[0], light_weight),
                    lerp(dark[1], light[1], light_weight),
                    lerp(dark[2], light[2], light_weight),
                ]
            }
        };

        let max_tint_alpha = lerp(0.68, 0.48, light_weight);
        let tint_alpha = tint * max_tint_alpha;

        // Adaptive Dual-Kawase passes: 0 passes when crystal clear, scaling smoothly up to 5.
        let blur_passes = if frost <= 0.01 {
            0
        } else {
            ((frost * 4.5).ceil() as usize).clamp(1, crate::blur::MAX_BLUR_LEVELS)
        };
        let blur_offset = 0.5 + frost * 2.0;

        ResolvedLook {
            frost,
            tint_rgb,
            tint_alpha,
            refraction,
            dispersion,
            saturation,
            rim_light,
            grain,
            light_weight,
            blur_passes,
            blur_offset,
        }
    }
}

/// Sanitized, GPU-ready optical parameters produced by [`LookParams::resolve`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ResolvedLook {
    pub frost: f32,
    pub tint_rgb: [f32; 3],
    pub tint_alpha: f32,
    pub refraction: f32,
    pub dispersion: f32,
    pub saturation: f32,
    pub rim_light: f32,
    pub grain: f32,
    pub light_weight: f32,
    pub blur_passes: usize,
    pub blur_offset: f32,
}

#[inline]
fn clamp_finite(v: f32, min: f32, max: f32, fallback: f32) -> f32 {
    if v.is_finite() {
        v.clamp(min, max)
    } else {
        fallback
    }
}

#[inline]
fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_resolve_to_valid_finite_ranges() {
        for preset in GlassPreset::ALL {
            let r = LookParams::from_preset(preset).resolve(0.5);
            assert!((0.0..=1.0).contains(&r.frost));
            assert!((0.0..=0.70).contains(&r.tint_alpha));
            assert!((0.0..=2.0).contains(&r.saturation));
            assert!(r.blur_passes <= crate::blur::MAX_BLUR_LEVELS);
            assert!(r.blur_offset.is_finite());
        }
    }

    #[test]
    fn every_preset_dispersion_is_in_the_documented_range() {
        for preset in GlassPreset::ALL {
            // Unresolved on purpose: `resolve` clamps and would hide a bad value.
            let dispersion = LookParams::from_preset(preset).dispersion;
            assert!(
                (0.0..=1.0).contains(&dispersion),
                "{preset:?} dispersion {dispersion}"
            );
        }
    }

    #[test]
    fn light_mode_caps_tint_alpha_to_prevent_white_washout() {
        let mut p = LookParams::from_preset(GlassPreset::LightFrost);
        p.tint = 1.0;
        let light = p.resolve(0.8);
        assert!(
            light.tint_alpha <= 0.49,
            "light mode tint alpha should stay translucent, got {}",
            light.tint_alpha
        );
        assert!(light.tint_rgb[0] > 0.9);
    }

    #[test]
    fn auto_tone_adapts_smoothly_to_backdrop_luma() {
        let mut p = LookParams::from_preset(GlassPreset::Liquid);
        p.tone = ToneMode::Auto;
        let on_dark = p.resolve(0.1);
        let on_light = p.resolve(0.9);
        assert_eq!(on_dark.light_weight, 0.0);
        assert_eq!(on_light.light_weight, 1.0);
        assert!(on_light.tint_rgb[0] > on_dark.tint_rgb[0]);
    }

    #[test]
    fn non_finite_inputs_are_sanitized_safely() {
        let p = LookParams {
            frost: f32::NAN,
            tint: f32::INFINITY,
            refraction: f32::NEG_INFINITY,
            dispersion: f32::NAN,
            saturation: f32::NAN,
            rim_light: f32::INFINITY,
            grain: f32::NAN,
            tint_color: Some([f32::NAN, 2.0, -1.0]),
            tone: ToneMode::Auto,
            ..LookParams::default()
        };
        let r = p.resolve(f32::NAN);
        assert_eq!(r.frost, 0.0);
        assert_eq!(r.blur_passes, 0);
        assert_eq!(r.saturation, 1.0);
        assert_eq!(r.tint_rgb, [0.5, 1.0, 0.0]);
    }
}
