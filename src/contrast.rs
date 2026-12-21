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
    /// Estimated composited glass surface RGB (`0.0..=1.0`).
    pub surface_rgb: [f32; 3],
    /// `true` when dark ink on light glass was chosen.
    pub is_light_surface: bool,
}

impl AdaptivePalette {
    /// Adjusts any sRGB foreground color in Oklab so it meets `min_contrast` against this glass surface.
    #[must_use]
    pub fn adapt_rgb(self, fg: [f32; 3], min_contrast: f32) -> [f32; 3] {
        ensure_readable_rgb(fg, self.surface_rgb, min_contrast)
    }

    /// Adjusts any sRGB text color in Oklab to meet WCAG AA (`4.5:1`) against this glass surface.
    #[must_use]
    pub fn adapt_text_rgb(self, fg: [f32; 3]) -> [f32; 3] {
        self.adapt_rgb(fg, 4.5)
    }

    /// Adjusts a `0xRRGGBBAA` color in Oklab to meet `min_contrast`, preserving its alpha byte.
    #[must_use]
    pub fn adapt_rgba(self, rgba: u32, min_contrast: f32) -> u32 {
        let fg = [
            ((rgba >> 24) & 0xff) as f32 / 255.0,
            ((rgba >> 16) & 0xff) as f32 / 255.0,
            ((rgba >> 8) & 0xff) as f32 / 255.0,
        ];
        let out = self.adapt_rgb(fg, min_contrast);
        let r = (out[0].clamp(0.0, 1.0) * 255.0).round() as u32;
        let g = (out[1].clamp(0.0, 1.0) * 255.0).round() as u32;
        let b = (out[2].clamp(0.0, 1.0) * 255.0).round() as u32;
        (r << 24) | (g << 16) | (b << 8) | (rgba & 0xff)
    }

    /// Adjusts a `0xRRGGBBAA` text/icon color in Oklab to meet WCAG AA (`4.5:1`), preserving alpha.
    #[must_use]
    pub fn adapt_text_rgba(self, rgba: u32) -> u32 {
        self.adapt_rgba(rgba, 4.5)
    }
}

/// Adjusts `fg` in perceptual Oklab lightness (preserving hue) until `wcag_contrast_ratio(out, bg) >= min_contrast`.
#[must_use]
pub fn ensure_readable_rgb(fg: [f32; 3], bg: [f32; 3], min_contrast: f32) -> [f32; 3] {
    let target_cr = if min_contrast.is_finite() {
        min_contrast.clamp(1.0, 21.0)
    } else {
        4.5
    };
    if wcag_contrast_ratio(fg, bg) >= target_cr {
        return fg;
    }

    let orig = crate::color::srgb_to_oklab(fg);
    let c_black = wcag_contrast_ratio([0.0, 0.0, 0.0], bg);
    let c_white = wcag_contrast_ratio([1.0, 1.0, 1.0], bg);
    let target_l = if c_black >= c_white { 0.0 } else { 1.0 };

    let mut lo = 0.0_f32;
    let mut hi = 1.0_f32;
    let mut best = if c_black >= c_white {
        [0.0, 0.0, 0.0]
    } else {
        [1.0, 1.0, 1.0]
    };

    for _ in 0..16 {
        let mid = 0.5 * (lo + hi);
        let cand_oklab = crate::color::Oklab {
            l: orig.l + (target_l - orig.l) * mid,
            a: orig.a * (1.0 - mid * 0.45),
            b: orig.b * (1.0 - mid * 0.45),
        };
        let cand = crate::color::oklab_to_srgb(cand_oklab);
        if wcag_contrast_ratio(cand, bg) >= target_cr {
            best = cand;
            hi = mid;
        } else {
            lo = mid;
        }
    }
    best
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
    let luma = reading.luma.clamp(0.0, 1.0);
    // Blend chroma-weighted dominant RGB (40%) with neutral backdrop luma (60%)
    // so small saturated regions never fool dark/light text selection.
    let base_rgb = [
        dom[0] * 0.40 + luma * 0.60,
        dom[1] * 0.40 + luma * 0.60,
        dom[2] * 0.40 + luma * 0.60,
    ];
    let a = look.tint_alpha.clamp(0.0, 1.0);
    // Estimate effective composited glass background RGB.
    let surface_rgb = [
        base_rgb[0] * (1.0 - a) + look.tint_rgb[0] * a,
        base_rgb[1] * (1.0 - a) + look.tint_rgb[1] * a,
        base_rgb[2] * (1.0 - a) + look.tint_rgb[2] * a,
    ];

    let light_ink = [0.96, 0.97, 0.99];
    let dark_ink = [0.09, 0.10, 0.13];

    let c_light = wcag_contrast_ratio(light_ink, surface_rgb);
    let c_dark = wcag_contrast_ratio(dark_ink, surface_rgb);

    if c_dark > c_light {
        AdaptivePalette {
            text_primary: dark_ink,
            text_secondary: ensure_readable_rgb([0.24, 0.26, 0.31], surface_rgb, 5.5),
            text_muted: ensure_readable_rgb([0.36, 0.39, 0.45], surface_rgb, 4.5),
            border_rgba: [0.0, 0.0, 0.0, 0.14],
            contrast_ratio: c_dark,
            surface_rgb,
            is_light_surface: true,
        }
    } else {
        AdaptivePalette {
            text_primary: light_ink,
            text_secondary: ensure_readable_rgb([0.78, 0.81, 0.86], surface_rgb, 5.5),
            text_muted: ensure_readable_rgb([0.60, 0.64, 0.70], surface_rgb, 4.5),
            border_rgba: [1.0, 1.0, 1.0, 0.16],
            contrast_ratio: c_light,
            surface_rgb,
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
    }

    #[test]
    fn adaptive_palette_uses_luma_when_dominant_is_dark_accent_on_bright_bg() {
        let clear_look = LookParams::from_preset(GlassPreset::Crystal).resolve(0.85);
        let bright_bg = BackdropReading {
            luma: 0.85,
            dominant_rgb: [0.15, 0.15, 0.20],
            prefers_light_ui: true,
        };
        let pal = adaptive_palette(bright_bg, clear_look);
        assert!(pal.is_light_surface);
        assert!(pal.contrast_ratio > 4.5);
        assert!(wcag_contrast_ratio(pal.text_muted, pal.surface_rgb) >= 4.5);
    }

    #[test]
    fn ensure_readable_rgb_fixes_gray_and_magenta_on_light_and_navy_on_dark() {
        let light_bg = [0.92, 0.94, 0.96];
        let fixed_gray = ensure_readable_rgb([0.65, 0.65, 0.65], light_bg, 4.5);
        assert!(wcag_contrast_ratio(fixed_gray, light_bg) >= 4.5);

        let fixed_magenta = ensure_readable_rgb([1.0, 0.45, 0.95], light_bg, 4.5);
        assert!(wcag_contrast_ratio(fixed_magenta, light_bg) >= 4.5);
        assert!(fixed_magenta[0] > fixed_magenta[1] && fixed_magenta[2] > fixed_magenta[1]);

        let dark_bg = [0.08, 0.09, 0.12];
        let fixed_navy = ensure_readable_rgb([0.10, 0.14, 0.35], dark_bg, 4.5);
        assert!(wcag_contrast_ratio(fixed_navy, dark_bg) >= 4.5);
    }
}
