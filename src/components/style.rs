//! Clear optical Liquid Glass visual design tokens driven by `ResolvedLook` and `AdaptivePalette`.

use crate::contrast::AdaptivePalette;
use crate::look::ResolvedLook;

/// Semantic surface role for a Liquid Glass UI element.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GlassSurfaceRole {
    Elevated,
    Control,
    RecessedTrack,
    ActivePill,
    AccentGlow,
    Overlay,
    Destructive,
}

fn rgb_to_rgba(rgb: [f32; 3], alpha: f32) -> u32 {
    let r = (rgb[0].clamp(0.0, 1.0) * 255.0).round() as u32;
    let g = (rgb[1].clamp(0.0, 1.0) * 255.0).round() as u32;
    let b = (rgb[2].clamp(0.0, 1.0) * 255.0).round() as u32;
    let a = (alpha.clamp(0.0, 1.0) * 255.0).round() as u32;
    (r << 24) | (g << 16) | (b << 8) | a
}

/// RGBA color tokens (`0xRRGGBBAA`) tuned for clear, colorless optical Liquid Glass.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GlassVisualTokens {
    pub is_dark: bool,
    pub fill: u32,
    pub top_specular: u32,
    pub bottom_rim: u32,
    pub border: u32,
    pub inner_rim: u32,
    pub active_fill: u32,
    pub active_border: u32,
    pub accent_orange: u32,
    pub text_primary: u32,
    pub text_secondary: u32,
    pub text_muted: u32,
    pub shadow: u32,
    pub track_fill: u32,
    pub knob_fill: u32,
    pub knob_border: u32,
    pub destructive_fill: u32,
    pub destructive_border: u32,
}

impl GlassVisualTokens {
    /// Derives clear optical Liquid Glass tokens directly from the active `ResolvedLook` and `AdaptivePalette`.
    #[must_use]
    pub fn from_look(look: ResolvedLook, palette: AdaptivePalette) -> Self {
        let is_dark = !palette.is_light_surface;
        let rim = look.rim_light.clamp(0.2, 2.0);
        let fill_alpha = (look.tint_alpha * 0.65).clamp(0.08, 0.72);
        let fill = rgb_to_rgba(look.tint_rgb, fill_alpha);

        if is_dark {
            Self {
                is_dark: true,
                fill,
                top_specular: rgb_to_rgba([1.0, 1.0, 1.0], (0.28 * rim).clamp(0.18, 0.65)),
                bottom_rim: rgb_to_rgba([1.0, 1.0, 1.0], (0.12 * rim).clamp(0.06, 0.30)),
                border: 0xffff_ff2a,
                inner_rim: 0xffff_ff18,
                active_fill: 0xffff_ff2c,
                active_border: 0xffff_ff66,
                accent_orange: palette.adapt_text_rgba(0xf74c_00ff),
                text_primary: rgb_to_rgba(palette.text_primary, 1.0),
                text_secondary: rgb_to_rgba(palette.text_secondary, 1.0),
                text_muted: rgb_to_rgba(palette.text_muted, 1.0),
                shadow: 0x0000_0055,
                track_fill: 0xffff_ff14,
                knob_fill: 0xffff_ffec,
                knob_border: 0xffff_ffaa,
                destructive_fill: 0xef44_4433,
                destructive_border: 0xf871_7188,
            }
        } else {
            Self {
                is_dark: false,
                fill,
                top_specular: rgb_to_rgba([1.0, 1.0, 1.0], (0.72 * rim).clamp(0.45, 0.95)),
                bottom_rim: rgb_to_rgba([0.08, 0.09, 0.12], 0.10),
                border: 0x0f17_2a22,
                inner_rim: 0xffff_ff88,
                active_fill: 0xffff_ff90,
                active_border: 0x0f17_2a48,
                accent_orange: palette.adapt_text_rgba(0xd941_00ff),
                text_primary: rgb_to_rgba(palette.text_primary, 1.0),
                text_secondary: rgb_to_rgba(palette.text_secondary, 1.0),
                text_muted: rgb_to_rgba(palette.text_muted, 1.0),
                shadow: 0x0f17_2a22,
                track_fill: 0x0f17_2a14,
                knob_fill: 0xffff_ffff,
                knob_border: 0x0f17_2a33,
                destructive_fill: 0xdc26_2622,
                destructive_border: 0xdc26_2666,
            }
        }
    }

    /// Returns the default clear Liquid Glass palette for dark or light mode.
    #[must_use]
    pub const fn for_tone(is_dark: bool) -> Self {
        if is_dark {
            Self {
                is_dark: true,
                fill: 0xffff_ff14,
                top_specular: 0xffff_ff4c,
                bottom_rim: 0xffff_ff1c,
                border: 0xffff_ff2a,
                inner_rim: 0xffff_ff18,
                active_fill: 0xffff_ff2c,
                active_border: 0xffff_ff66,
                accent_orange: 0xf74c_00ff,
                text_primary: 0xf5f5_f7ff,
                text_secondary: 0xd4d4_d8ff,
                text_muted: 0xa1a1_aaff,
                shadow: 0x0000_0055,
                track_fill: 0xffff_ff14,
                knob_fill: 0xffff_ffec,
                knob_border: 0xffff_ffaa,
                destructive_fill: 0xef44_4433,
                destructive_border: 0xf871_7188,
            }
        } else {
            Self {
                is_dark: false,
                fill: 0xffff_ff55,
                top_specular: 0xffff_ffcc,
                bottom_rim: 0x0f17_2a18,
                border: 0x0f17_2a22,
                inner_rim: 0xffff_ff88,
                active_fill: 0xffff_ff90,
                active_border: 0x0f17_2a48,
                accent_orange: 0xd941_00ff,
                text_primary: 0x0909_0bff,
                text_secondary: 0x2727_2aff,
                text_muted: 0x5252_5bff,
                shadow: 0x0f17_2a22,
                track_fill: 0x0f17_2a14,
                knob_fill: 0xffff_ffff,
                knob_border: 0x0f17_2a33,
                destructive_fill: 0xdc26_2622,
                destructive_border: 0xdc26_2666,
            }
        }
    }

    /// Returns `(fill_rgba, border_rgba)` for a given [`GlassSurfaceRole`].
    #[must_use]
    pub const fn role_colors(self, role: GlassSurfaceRole) -> (u32, u32) {
        match role {
            GlassSurfaceRole::Elevated => (self.fill, self.border),
            GlassSurfaceRole::Control => (self.fill, self.border),
            GlassSurfaceRole::RecessedTrack => (self.track_fill, self.inner_rim),
            GlassSurfaceRole::ActivePill => (self.active_fill, self.active_border),
            GlassSurfaceRole::AccentGlow => (self.active_fill, self.active_border),
            GlassSurfaceRole::Overlay => (self.fill, self.top_specular),
            GlassSurfaceRole::Destructive => (self.destructive_fill, self.destructive_border),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::look::{GlassPreset, LookParams};
    use crate::luma::BackdropReading;

    #[test]
    fn tokens_derive_from_look_and_palette() {
        let look = LookParams::from_preset(GlassPreset::Crystal).resolve(0.15);
        let pal = crate::contrast::adaptive_palette(BackdropReading::default(), look);
        let tok = GlassVisualTokens::from_look(look, pal);
        assert!(tok.is_dark);
        assert_ne!(tok.accent_orange & 0xff, 0);
    }
}
