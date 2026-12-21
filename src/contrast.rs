//! WCAG 2.1 contrast calculation and adaptive foreground text palette for glass surfaces.

use crate::look::ResolvedLook;
use crate::luma::BackdropReading;

/// Adaptive foreground palette guaranteed to stay readable over a glass surface.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AdaptivePalette {
    /// Primary text/icon RGB (`0.0..=1.0`).
    pub text_primary: [f32; 3],
    /// Secondary label RGB (`0.0..=1.0`).
    pub text_secondary: [f32; 3],
    /// Muted hint / metadata RGB (`0.0..=1.0`).
    pub text_muted: [f32; 3],
    /// Subtle hairline border RGBA (`0.0..=1.0`).
    pub border_rgba: [f32; 4],
    /// Estimated WCAG 2.1 contrast ratio of `text_primary` against the composited glass.
    pub contrast_ratio: f32,
    /// `true` when dark ink on light glass was chosen.
    pub is_light_surface: bool,
}

/// Computes WCAG 2.1 relative luminance for an sRGB triple (`0.0..=1.0`).
#[must_use]
pub fn relative_luminance(rgb: [f32; 3]) -> f32 {
    let lin = |c: f32| {
        let c = if c.is_finite() {
            c.clamp(0.0, 1.0)
        } else {
            0.0
        };
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * lin(rgb[0]) + 0.7152 * lin(rgb[1]) + 0.0722 * lin(rgb[2])
}

/// Computes the WCAG 2.1 contrast ratio (`1.0..=21.0`) between two sRGB colors.
#[must_use]
pub fn wcag_contrast_ratio(fg: [f32; 3], bg: [f32; 3]) -> f32 {
    let l1 = relative_luminance(fg);
    let l2 = relative_luminance(bg);
    let (hi, lo) = if l1 >= l2 { (l1, l2) } else { (l2, l1) };
    (hi + 0.05) / (lo + 0.05)
}

/// Chooses an optimal dark-ink or light-ink UI palette for the composited glass surface.
#[must_use]
pub fn adaptive_palette(reading: BackdropReading, look: ResolvedLook) -> AdaptivePalette {
    let dom = reading.dominant_rgb;
    let a = look.tint_alpha.clamp(0.0, 1.0);
    // Estimate effective composited glass background RGB.
    let surface_rgb = [
        dom[0] * (1.0 - a) + look.tint_rgb[0] * a,
        dom[1] * (1.0 - a) + look.tint_rgb[1] * a,
        dom[2] * (1.0 - a) + look.tint_rgb[2] * a,
    ];

    let light_ink = [0.96, 0.97, 0.99];
    let dark_ink = [0.09, 0.10, 0.13];

    let c_light = wcag_contrast_ratio(light_ink, surface_rgb);
    let c_dark = wcag_contrast_ratio(dark_ink, surface_rgb);

    if c_dark > c_light {
        AdaptivePalette {
            text_primary: dark_ink,
            text_secondary: [0.24, 0.26, 0.31],
            text_muted: [0.36, 0.39, 0.45],
            border_rgba: [0.0, 0.0, 0.0, 0.14],
            contrast_ratio: c_dark,
            is_light_surface: true,
        }
    } else {
        AdaptivePalette {
            text_primary: light_ink,
            text_secondary: [0.78, 0.81, 0.86],
            text_muted: [0.60, 0.64, 0.70],
            border_rgba: [1.0, 1.0, 1.0, 0.16],
            contrast_ratio: c_light,
            is_light_surface: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::look::{GlassPreset, LookParams};

    #[test]
    fn wcag_contrast_ratio_matches_black_white_reference() {
        let ratio = wcag_contrast_ratio([1.0, 1.0, 1.0], [0.0, 0.0, 0.0]);
        assert!((ratio - 21.0).abs() < 0.01);
        assert!((wcag_contrast_ratio([0.5, 0.5, 0.5], [0.5, 0.5, 0.5]) - 1.0).abs() < 0.01);
    }

    #[test]
    fn adaptive_palette_picks_dark_ink_on_light_glass_and_light_ink_on_dark_glass() {
        let dark_look = LookParams::from_preset(GlassPreset::Obsidian).resolve(0.1);
        let dark_bg = BackdropReading {
            luma: 0.1,
            dominant_rgb: [0.08, 0.09, 0.12],
            prefers_light_ui: false,
        };
        let p_dark = adaptive_palette(dark_bg, dark_look);
        assert!(!p_dark.is_light_surface);
        assert!(p_dark.contrast_ratio > 10.0);

        let light_look = LookParams::from_preset(GlassPreset::LightFrost).resolve(0.9);
        let light_bg = BackdropReading {
            luma: 0.9,
            dominant_rgb: [0.92, 0.94, 0.96],
            prefers_light_ui: true,
        };
        let p_light = adaptive_palette(light_bg, light_look);
        assert!(p_light.is_light_surface);
        assert!(p_light.contrast_ratio > 10.0);
    }
}
