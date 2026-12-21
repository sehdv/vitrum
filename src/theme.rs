//! Cohesive [`GlassTheme`] bundles combining optical looks, shadows, corner geometry,
//! and WCAG-verified adaptive text palettes.

use crate::contrast::{AdaptivePalette, adaptive_palette};
use crate::look::{GlassPreset, LookParams};
use crate::luma::BackdropReading;
use crate::quality::QualityTier;
use crate::renderer::GlassOptions;
use crate::shape::{CornerStyle, DropShadow, GlassShape};

/// Complete visual theme for a Vitrum glass window.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GlassTheme {
    pub look: LookParams,
    pub corner_radius: f32,
    pub corner_style: CornerStyle,
    pub shadow: DropShadow,
    pub cursor_sheen: f32,
    pub vibrancy: f32,
}

impl GlassTheme {
    /// Crisp dark liquid glass theme with squircle corners and subtle cursor sheen.
    #[must_use]
    pub const fn dark_liquid() -> Self {
        Self {
            look: LookParams::from_preset(GlassPreset::Liquid),
            corner_radius: 16.0,
            corner_style: CornerStyle::Squircle(4.5),
            shadow: DropShadow {
                opacity: 0.42,
                blur_px: 26.0,
                offset_y_px: 10.0,
            },
            cursor_sheen: 0.40,
            vibrancy: 0.25,
        }
    }

    /// Creamy dark frosted glass theme ideal for terminals and editors.
    #[must_use]
    pub const fn dark_frosted() -> Self {
        Self {
            look: LookParams::from_preset(GlassPreset::Frosted),
            corner_radius: 14.0,
            corner_style: CornerStyle::Squircle(4.5),
            shadow: DropShadow {
                opacity: 0.45,
                blur_px: 28.0,
                offset_y_px: 10.0,
            },
            cursor_sheen: 0.30,
            vibrancy: 0.35,
        }
    }

    /// Airy light frosted glass theme tuned for crisp dark ink legibility.
    #[must_use]
    pub const fn light_frosted() -> Self {
        Self {
            look: LookParams::from_preset(GlassPreset::LightFrost),
            corner_radius: 16.0,
            corner_style: CornerStyle::Squircle(4.5),
            shadow: DropShadow {
                opacity: 0.24,
                blur_px: 24.0,
                offset_y_px: 8.0,
            },
            cursor_sheen: 0.45,
            vibrancy: 0.20,
        }
    }

    /// Converts this theme into full-window [`GlassOptions`].
    #[must_use]
    pub const fn to_options(self) -> GlassOptions {
        GlassOptions {
            look: self.look,
            shape: GlassShape::FullWindow {
                corner_radius_px: self.corner_radius,
                corner_style: self.corner_style,
            },
            shadow: self.shadow,
            cursor_sheen: self.cursor_sheen,
            quality: QualityTier::Balanced,
        }
    }

    /// Resolves a WCAG-verified [`AdaptivePalette`] for this theme over `reading`.
    #[must_use]
    pub fn palette_for(self, reading: BackdropReading) -> AdaptivePalette {
        adaptive_palette(reading, self.look.resolve(reading.luma))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glass_themes_produce_valid_options_and_high_contrast_palettes() {
        let dark_bg = BackdropReading {
            luma: 0.15,
            dominant_rgb: [0.1, 0.12, 0.15],
            prefers_light_ui: false,
        };
        let p_dark = GlassTheme::dark_frosted().palette_for(dark_bg);
        assert!(!p_dark.is_light_surface);
        assert!(p_dark.contrast_ratio > 7.0);

        let light_bg = BackdropReading {
            luma: 0.88,
            dominant_rgb: [0.9, 0.92, 0.95],
            prefers_light_ui: true,
        };
        let p_light = GlassTheme::light_frosted().palette_for(light_bg);
        assert!(p_light.is_light_surface);
        assert!(p_light.contrast_ratio > 7.0);

        let opts = GlassTheme::dark_liquid().to_options();
        assert_eq!(opts.cursor_sheen, 0.40);
    }
}
