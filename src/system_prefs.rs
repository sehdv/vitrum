//! Windows system theme, transparency, high-contrast, and accent color preferences.

use windows::Win32::Graphics::Dwm::DwmGetColorizationColor;
use windows::Win32::Graphics::Gdi::{COLOR_WINDOW, COLOR_WINDOWTEXT, GetSysColor};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
use windows::Win32::UI::WindowsAndMessaging::{
    SPI_GETCLIENTAREAANIMATION, SPI_GETHIGHCONTRAST, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
    SystemParametersInfoW,
};
use windows_core::{BOOL, HSTRING};

use crate::look::{LookParams, ToneMode};
use crate::surface::SurfaceRelief;

/// Snapshot of Windows personalization and accessibility settings affecting glass rendering.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SystemGlassPrefs {
    /// Whether Windows apps are configured to use Light mode (`AppsUseLightTheme != 0`).
    pub apps_use_light_theme: bool,
    /// Whether Windows Personalization transparency effects are enabled.
    pub transparency_enabled: bool,
    /// Whether Windows High Contrast accessibility mode is currently active.
    pub high_contrast: bool,
    /// Whether client-area UI animations are enabled by the user.
    pub animations_enabled: bool,
    /// Optional DWM accent color normalized to `0.0..=1.0` linear-ish RGB.
    pub accent_rgb: Option<[f32; 3]>,
}

impl Default for SystemGlassPrefs {
    fn default() -> Self {
        Self {
            apps_use_light_theme: false,
            transparency_enabled: true,
            high_contrast: false,
            animations_enabled: true,
            accent_rgb: None,
        }
    }
}

impl SystemGlassPrefs {
    /// Returns the preferred glass [`ToneMode`] matching Windows app theme settings.
    #[must_use]
    pub const fn preferred_tone(self) -> ToneMode {
        if self.apps_use_light_theme {
            ToneMode::Light
        } else {
            ToneMode::Dark
        }
    }
}

/// Decodes a Windows `0xAARRGGBB` colorization DWORD into normalized RGB floats.
#[must_use]
pub fn decode_argb_colorization(argb: u32) -> [f32; 3] {
    let r = ((argb >> 16) & 0xFF) as f32 / 255.0;
    let g = ((argb >> 8) & 0xFF) as f32 / 255.0;
    let b = (argb & 0xFF) as f32 / 255.0;
    [r, g, b]
}

/// A GDI `COLORREF` is `0x00BBGGRR`, the reverse of the colorization order.
fn decode_colorref(colorref: u32) -> [f32; 3] {
    let [b, g, r] = decode_argb_colorization(colorref);
    [r, g, b]
}

/// The system's window background colour as sRGB display values.
#[must_use]
pub fn query_window_rgb() -> [f32; 3] {
    // SAFETY: `GetSysColor` takes an index by value and has no preconditions.
    decode_colorref(unsafe { GetSysColor(COLOR_WINDOW) })
}

/// The system's window text colour as sRGB display values.
#[must_use]
pub(crate) fn query_window_text_rgb() -> [f32; 3] {
    // SAFETY: `GetSysColor` takes an index by value and has no preconditions.
    decode_colorref(unsafe { GetSysColor(COLOR_WINDOWTEXT) })
}

fn read_hkcu_personalize_dword(value_name: &str) -> Option<u32> {
    let subkey = HSTRING::from("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");
    let value = HSTRING::from(value_name);
    let mut data: u32 = 0;
    let mut size = std::mem::size_of::<u32>() as u32;
    // SAFETY: `subkey` and `value` are valid null-terminated HSTRINGs and `data` points to `size` bytes.
    let err = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            &subkey,
            &value,
            RRF_RT_REG_DWORD,
            None,
            Some((&mut data as *mut u32).cast()),
            Some(&mut size),
        )
    };
    if err.is_ok() { Some(data) } else { None }
}

/// Queries live Windows Personalization, High Contrast, animation, and DWM accent settings.
#[must_use]
pub fn query_system_glass_prefs() -> SystemGlassPrefs {
    let apps_use_light_theme =
        read_hkcu_personalize_dword("AppsUseLightTheme").is_some_and(|v| v != 0);
    let transparency_enabled =
        read_hkcu_personalize_dword("EnableTransparency").is_none_or(|v| v != 0);

    let mut hc = HIGHCONTRASTW {
        cbSize: std::mem::size_of::<HIGHCONTRASTW>() as u32,
        ..Default::default()
    };
    // SAFETY: `hc.cbSize` is initialized to the exact struct size and `hc` is valid for writes.
    let hc_ok = unsafe {
        SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            hc.cbSize,
            Some((&mut hc as *mut HIGHCONTRASTW).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
        .is_ok()
    };
    let high_contrast = hc_ok && hc.dwFlags.contains(HCF_HIGHCONTRASTON);

    let mut anim_flag: BOOL = BOOL::from(true);
    // SAFETY: `anim_flag` is a valid out-pointer for `SPI_GETCLIENTAREAANIMATION`.
    let anim_ok = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some((&mut anim_flag as *mut BOOL).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
        .is_ok()
    };
    let animations_enabled = if anim_ok { anim_flag.as_bool() } else { true };

    let mut colorization: u32 = 0;
    let mut opaque_blend = BOOL::default();
    // SAFETY: Both pointers are valid writable stack variables.
    let accent_rgb = unsafe {
        DwmGetColorizationColor(&mut colorization, &mut opaque_blend)
            .ok()
            .map(|()| decode_argb_colorization(colorization))
    };

    SystemGlassPrefs {
        apps_use_light_theme,
        transparency_enabled,
        high_contrast,
        animations_enabled,
        accent_rgb,
    }
}

/// Adapts a [`LookParams`] surface to respect accessibility settings (High Contrast / Transparency off).
#[must_use]
pub fn effective_look_for_prefs(base: LookParams, prefs: SystemGlassPrefs) -> LookParams {
    let resolved_tone = match base.tone {
        ToneMode::Auto => prefs.preferred_tone(),
        other => other,
    };
    if prefs.high_contrast || !prefs.transparency_enabled {
        return LookParams {
            frost: 0.0,
            tint: base.tint.clamp(0.88, 1.0),
            refraction: 0.0,
            dispersion: 0.0,
            saturation: 1.0,
            rim_light: 0.0,
            grain: 0.0,
            tint_color: base.tint_color,
            tone: resolved_tone,
            surface: SurfaceRelief::SMOOTH,
        };
    }
    LookParams {
        tone: resolved_tone,
        ..base
    }
}

/// The opaque colour a pane must show in place of the backdrop, or `None` if it stays glass.
///
/// High contrast gives the window colour. Transparency off gives the look's own tint colour.
#[must_use]
pub fn solid_backdrop_for_prefs(
    mut look: LookParams,
    prefs: SystemGlassPrefs,
    window_rgb: [f32; 3],
) -> Option<[f32; 3]> {
    if prefs.high_contrast {
        look.tint_color = Some(window_rgb);
    } else if prefs.transparency_enabled {
        return None;
    }
    if look.tone == ToneMode::Auto {
        look.tone = prefs.preferred_tone();
    }
    // `resolve` picks the tone's base colour and bounds hostile values; a tint colour ignores luma.
    Some(look.resolve(0.5).tint_rgb)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::look::GlassPreset;

    #[test]
    fn high_contrast_and_disabled_transparency_flatten_refraction() {
        let base = LookParams::from_preset(GlassPreset::VisionGlass);
        let prefs = SystemGlassPrefs {
            apps_use_light_theme: true,
            transparency_enabled: false,
            high_contrast: true,
            animations_enabled: false,
            accent_rgb: Some([0.0, 0.47, 0.84]),
        };
        let adapted = effective_look_for_prefs(base, prefs);
        assert_eq!(adapted.tone, ToneMode::Light);
        assert_eq!(adapted.frost, 0.0);
        assert_eq!(adapted.refraction, 0.0);
        assert_eq!(adapted.dispersion, 0.0);
        assert!(adapted.tint >= 0.88);
    }

    #[test]
    fn colorref_is_read_as_bgr() {
        for (colorref, [r, g, b]) in [
            (0x0000_0000, [0, 0, 0]),
            (0x00FF_FFFF, [255, 255, 255]),
            (0x0000_00FF, [255, 0, 0]),
            (0x0000_FF00, [0, 255, 0]),
            (0x00FF_0000, [0, 0, 255]),
            (0x0030_2010, [16, 32, 48]),
            (0xAB30_2010, [16, 32, 48]),
        ] {
            let want = [r, g, b].map(|v: u8| f32::from(v) / 255.0);
            assert_eq!(decode_colorref(colorref), want, "{colorref:#010x}");
        }
    }

    #[test]
    fn live_system_prefs_and_argb_decode_succeed() {
        let rgb = decode_argb_colorization(0xFF3399CC);
        assert!((rgb[0] - 0.2).abs() < 0.01);
        assert!((rgb[1] - 0.6).abs() < 0.01);
        assert!((rgb[2] - 0.8).abs() < 0.01);

        let live = query_system_glass_prefs();
        if let Some([r, g, b]) = live.accent_rgb {
            assert!((0.0..=1.0).contains(&r));
            assert!((0.0..=1.0).contains(&g));
            assert!((0.0..=1.0).contains(&b));
        }
    }
}

#[cfg(test)]
#[path = "tests/selfcheck_window_text.rs"]
mod selfcheck_window_text;
