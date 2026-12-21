//! Wallpaper-adaptive vibrant tinting that subtly echoes the dominant backdrop color
//! while preserving text legibility in both dark and light modes.

use crate::look::{LookParams, ToneMode};
use crate::luma::BackdropReading;

/// Blends the backdrop's dominant RGB into `look`'s tint color at `strength` (`0.0..=1.0`).
#[must_use]
pub fn apply_vibrancy(mut look: LookParams, reading: BackdropReading, strength: f32) -> LookParams {
    let s = if strength.is_finite() {
        strength.clamp(0.0, 1.0)
    } else {
        0.0
    };
    if s <= 0.001 {
        return look;
    }

    let base = match look.tint_color {
        Some(rgb) => rgb,
        None => match look.tone {
            ToneMode::Dark => [0.06, 0.07, 0.09],
            ToneMode::Light => [0.95, 0.96, 0.98],
            ToneMode::Auto => {
                if reading.prefers_light_ui {
                    [0.95, 0.96, 0.98]
                } else {
                    [0.06, 0.07, 0.09]
                }
            }
        },
    };

    // Cap dominant tint blend to 0.35 so vibrant accents shine without overpowering dark/light base.
    let blend = s * 0.35;
    let dom = reading.dominant_rgb;
    let mixed = [
        lerp_clamped(base[0], dom[0], blend),
        lerp_clamped(base[1], dom[1], blend),
        lerp_clamped(base[2], dom[2], blend),
    ];
    look.tint_color = Some(mixed);
    look
}

#[inline]
fn lerp_clamped(a: f32, b: f32, t: f32) -> f32 {
    let a = if a.is_finite() {
        a.clamp(0.0, 1.0)
    } else {
        0.5
    };
    let b = if b.is_finite() {
        b.clamp(0.0, 1.0)
    } else {
        0.5
    };
    (a + (b - a) * t).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::look::GlassPreset;

    #[test]
    fn vibrancy_pulls_dark_tint_toward_dominant_wallpaper_hue() {
        let base = LookParams::from_preset(GlassPreset::Frosted);
        let reading = BackdropReading {
            luma: 0.25,
            dominant_rgb: [0.1, 0.3, 0.95],
            prefers_light_ui: false,
        };
        let vibrant = apply_vibrancy(base, reading, 1.0);
        let rgb = vibrant.tint_color.expect("tint_color set");
        assert!(
            rgb[2] > rgb[0] + 0.2,
            "blue channel should lead, got {rgb:?}"
        );
        assert!(
            rgb[2] < 0.5,
            "dark mode base should remain dark, got {rgb:?}"
        );
    }

    #[test]
    fn vibrancy_zero_or_nan_leaves_look_unchanged() {
        let base = LookParams::default();
        let reading = BackdropReading::default();
        assert_eq!(apply_vibrancy(base, reading, 0.0), base);
        assert_eq!(apply_vibrancy(base, reading, f32::NAN), base);
    }
}
