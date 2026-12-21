//! Per-monitor HDR capability detection and filmic tone-mapping utilities.

use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Dxgi::Common::DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020;
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, IDXGIAdapter1, IDXGIFactory1, IDXGIOutput, IDXGIOutput6,
};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MONITORINFOEXW, MonitorFromWindow,
};
use windows_core::Interface;

use crate::types::Hwnd;

/// SDR reference white level in nits under Windows Advanced Color composition.
pub const SDR_WHITE_NITS: f32 = 80.0;

/// Color space and luminance metadata for a target display.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DisplayColorInfo {
    /// Whether the display is currently outputting HDR10 / scRGB wide color.
    pub is_hdr: bool,
    /// Peak display luminance in nits (`cd/m^2`).
    pub max_luminance_nits: f32,
    /// Minimum black luminance in nits.
    pub min_luminance_nits: f32,
    /// Maximum sustained full-frame luminance in nits.
    pub max_full_frame_nits: f32,
    /// Display wire bit depth per channel.
    pub bits_per_color: u32,
}

impl Default for DisplayColorInfo {
    fn default() -> Self {
        Self {
            is_hdr: false,
            max_luminance_nits: SDR_WHITE_NITS,
            min_luminance_nits: 0.0,
            max_full_frame_nits: SDR_WHITE_NITS,
            bits_per_color: 8,
        }
    }
}

/// Queries `IDXGIOutput6` luminance metadata for the monitor hosting `hwnd`.
///
/// Returns SDR defaults if DXGI output enumeration fails or the monitor cannot be matched.
#[must_use]
pub fn query_monitor_hdr_info(hwnd: Hwnd) -> DisplayColorInfo {
    if hwnd.0 == 0 {
        return DisplayColorInfo::default();
    }
    let win_hwnd = HWND(hwnd.0 as *mut std::ffi::c_void);
    // SAFETY: `hwnd` was checked non-zero and `MONITOR_DEFAULTTONEAREST` always returns a valid HMONITOR.
    let monitor = unsafe { MonitorFromWindow(win_hwnd, MONITOR_DEFAULTTONEAREST) };
    if monitor.is_invalid() {
        return DisplayColorInfo::default();
    }
    let mut mi = MONITORINFOEXW {
        monitorInfo: MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFOEXW>() as u32,
            ..Default::default()
        },
        ..Default::default()
    };
    // SAFETY: `mi.monitorInfo.cbSize` is initialized to the exact size of `MONITORINFOEXW`.
    let got_info = unsafe {
        GetMonitorInfoW(monitor, (&mut mi.monitorInfo as *mut MONITORINFO).cast()).as_bool()
    };
    if !got_info {
        return DisplayColorInfo::default();
    }

    // SAFETY: `CreateDXGIFactory1` creates a valid COM factory pointer on success.
    let Ok(factory) = (unsafe { CreateDXGIFactory1::<IDXGIFactory1>() }) else {
        return DisplayColorInfo::default();
    };
    let mut adapter_idx = 0u32;
    // SAFETY: DXGI enumeration calls increment indices until `DXGI_ERROR_NOT_FOUND`.
    while let Ok(adapter) = unsafe { factory.EnumAdapters1(adapter_idx) } {
        adapter_idx += 1;
        if let Some(found) = inspect_adapter_outputs(&adapter, &mi.szDevice) {
            return found;
        }
    }
    DisplayColorInfo::default()
}

fn inspect_adapter_outputs(
    adapter: &IDXGIAdapter1,
    target_device: &[u16; 32],
) -> Option<DisplayColorInfo> {
    let mut out_idx = 0u32;
    // SAFETY: Output enumeration stops cleanly on `DXGI_ERROR_NOT_FOUND`.
    while let Ok(output) = unsafe { adapter.EnumOutputs(out_idx) } {
        out_idx += 1;
        if let Some(info) = inspect_single_output(&output, target_device) {
            return Some(info);
        }
    }
    None
}

fn inspect_single_output(
    output: &IDXGIOutput,
    target_device: &[u16; 32],
) -> Option<DisplayColorInfo> {
    let out6: IDXGIOutput6 = output.cast().ok()?;
    // SAFETY: `GetDesc1` writes into a fresh `DXGI_OUTPUT_DESC1` struct.
    let desc = unsafe { out6.GetDesc1().ok()? };
    if desc.DeviceName != *target_device {
        return None;
    }
    let is_hdr = desc.ColorSpace == DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020;
    Some(DisplayColorInfo {
        is_hdr,
        max_luminance_nits: desc.MaxLuminance.max(SDR_WHITE_NITS),
        min_luminance_nits: desc.MinLuminance.max(0.0),
        max_full_frame_nits: desc.MaxFullFrameLuminance.max(SDR_WHITE_NITS),
        bits_per_color: desc.BitsPerColor.max(8),
    })
}

fn sanitize_positive(v: f32) -> f32 {
    if v.is_finite() { v.max(0.0) } else { 0.0 }
}

/// Applies ACES filmic tone mapping scaled by display luminance headroom (`max_nits / 80`).
#[must_use]
pub fn aces_tonemap_rgb(rgb: [f32; 3], max_nits: f32) -> [f32; 3] {
    let headroom = if max_nits.is_finite() && max_nits > SDR_WHITE_NITS {
        (max_nits / SDR_WHITE_NITS).clamp(1.0, 12.5)
    } else {
        1.0
    };
    let a = 2.51f32;
    let b = 0.03f32;
    let c = 2.43f32;
    let d = 0.59f32;
    let e = 0.14f32;
    rgb.map(|ch| {
        let x = sanitize_positive(ch) / headroom;
        let mapped = (x * (a * x + b)) / (x * (c * x + d) + e);
        mapped.clamp(0.0, 1.0)
    })
}

/// Applies simple Reinhard tone mapping (`x / (1 + x)`) with finite sanitization.
#[must_use]
pub fn reinhard_tonemap_rgb(rgb: [f32; 3]) -> [f32; 3] {
    rgb.map(|ch| {
        let x = sanitize_positive(ch);
        (x / (1.0 + x)).clamp(0.0, 1.0)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hdr_tonemapping_handles_extended_ranges_and_non_finite_inputs() {
        let mapped_sdr = aces_tonemap_rgb([4.0, 1.0, 0.2], 80.0);
        let mapped_hdr = aces_tonemap_rgb([4.0, 1.0, 0.2], 1000.0);
        for ch in mapped_sdr.into_iter().chain(mapped_hdr) {
            assert!(ch.is_finite() && (0.0..=1.0).contains(&ch));
        }
        assert!(mapped_hdr[0] < mapped_sdr[0]);

        let reinhard = reinhard_tonemap_rgb([f32::NAN, -1.0, 3.0]);
        assert_eq!(reinhard[0], 0.0);
        assert_eq!(reinhard[1], 0.0);
        assert!((reinhard[2] - 0.75).abs() < 1e-5);
    }

    #[test]
    fn null_hwnd_hdr_query_returns_sdr_defaults() {
        let info = query_monitor_hdr_info(Hwnd(0));
        assert!(!info.is_hdr);
        assert_eq!(info.max_luminance_nits, SDR_WHITE_NITS);
        assert_eq!(info.bits_per_color, 8);
    }
}
