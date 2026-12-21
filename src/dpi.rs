//! Per-monitor DPI scaling helpers converting logical UI units to physical pixels.

use std::ffi::c_void;

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::HiDpi::GetDpiForWindow;

use crate::components::UiRect;
use crate::lens::LensSpec;
use crate::types::Hwnd;

/// Standard Windows 100% baseline DPI.
pub const BASE_DPI: u32 = 96;

/// Queries the effective DPI scale factor for `hwnd` (`1.0` at 96 DPI, `1.5` at 144 DPI, etc.).
#[must_use]
pub fn window_scale_factor(hwnd: Hwnd) -> f32 {
    // SAFETY: `GetDpiForWindow` returns 0 if `hwnd` is invalid; we guard against 0.
    let dpi = unsafe { GetDpiForWindow(HWND(hwnd.0 as *mut c_void)) };
    dpi_to_scale(dpi)
}

/// Converts a raw Win32 DPI value to a positive scale factor (falling back to `1.0` for 0).
#[must_use]
pub fn dpi_to_scale(dpi: u32) -> f32 {
    if dpi == 0 {
        1.0
    } else {
        (dpi as f32 / BASE_DPI as f32).clamp(0.5, 6.0)
    }
}

/// Scales a logical [`UiRect`] into physical pixels using `scale_factor`.
#[must_use]
pub fn scale_rect(rect: UiRect, scale_factor: f32) -> UiRect {
    let s = if scale_factor.is_finite() {
        scale_factor.clamp(0.5, 6.0)
    } else {
        1.0
    };
    UiRect::new(rect.x * s, rect.y * s, rect.width * s, rect.height * s)
}

/// Scales a logical [`LensSpec`] into physical pixels using `scale_factor`.
#[must_use]
pub fn scale_lens(spec: LensSpec, scale_factor: f32) -> LensSpec {
    let s = if scale_factor.is_finite() {
        scale_factor.clamp(0.5, 6.0)
    } else {
        1.0
    };
    LensSpec {
        x: spec.x * s,
        y: spec.y * s,
        width: (spec.width * s).max(1.0),
        height: (spec.height * s).max(1.0),
        corner_radius: (spec.corner_radius * s).max(0.0),
        ..spec
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dpi_to_scale_handles_standard_and_zero_dpi() {
        assert_eq!(dpi_to_scale(0), 1.0);
        assert_eq!(dpi_to_scale(96), 1.0);
        assert!((dpi_to_scale(144) - 1.5).abs() < 1e-4);
        assert!((dpi_to_scale(192) - 2.0).abs() < 1e-4);
    }

    #[test]
    fn scale_rect_and_lens_convert_logical_to_physical() {
        let r = scale_rect(UiRect::new(10.0, 20.0, 100.0, 40.0), 1.5);
        assert_eq!(r, UiRect::new(15.0, 30.0, 150.0, 60.0));

        let l = scale_lens(LensSpec::capsule(10.0, 20.0, 80.0, 30.0), 2.0);
        assert_eq!(l.x, 20.0);
        assert_eq!(l.width, 160.0);
        assert_eq!(l.corner_radius, 30.0);
    }
}
