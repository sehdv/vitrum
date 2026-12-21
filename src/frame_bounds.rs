//! Visible window frame bounds alignment using `DWMWA_EXTENDED_FRAME_BOUNDS`.
//!
//! On Windows 10/11, `GetWindowRect` includes invisible 7px resize drop-shadow borders on the
//! left, right, and bottom edges. Querying `DWMWA_EXTENDED_FRAME_BOUNDS` aligns capture UVs and
//! glass rim lighting pixel-for-pixel with the visible window edge.

use std::ffi::c_void;

use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Dwm::{DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute};
use windows::Win32::UI::WindowsAndMessaging::GetWindowRect;

use crate::types::{CaptureError, Hwnd, ScreenRect};

/// Computes `[left, top, right, bottom]` inset in pixels between `window_rect` and `visible_rect`.
#[must_use]
pub fn visible_frame_inset(window_rect: ScreenRect, visible_rect: ScreenRect) -> [f32; 4] {
    let left = (visible_rect.left - window_rect.left).max(0) as f32;
    let top = (visible_rect.top - window_rect.top).max(0) as f32;
    let right = (window_rect.right - visible_rect.right).max(0) as f32;
    let bottom = (window_rect.bottom - visible_rect.bottom).max(0) as f32;
    [left, top, right, bottom]
}

/// Returns the visible screen-space bounding box of `hwnd`.
///
/// Prefers `DWMWA_EXTENDED_FRAME_BOUNDS` (stripping Win11's invisible resize frame borders)
/// and falls back cleanly to `GetWindowRect` if DWM composition is unavailable.
pub fn visible_window_bounds(hwnd: Hwnd) -> Result<ScreenRect, CaptureError> {
    let raw = HWND(hwnd.0 as *mut c_void);
    let mut ext = RECT::default();
    // SAFETY: `DWMWA_EXTENDED_FRAME_BOUNDS` writes one `RECT` (`16` bytes) into `ext`.
    let dwm_ok = unsafe {
        DwmGetWindowAttribute(
            raw,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            (&raw mut ext).cast(),
            std::mem::size_of::<RECT>() as u32,
        )
    }
    .is_ok();
    if dwm_ok {
        let sr = ScreenRect {
            left: ext.left,
            top: ext.top,
            right: ext.right,
            bottom: ext.bottom,
        };
        if sr.width() > 0 && sr.height() > 0 {
            return Ok(sr);
        }
    }

    let mut rc = RECT::default();
    // SAFETY: `raw` is the target window handle; `GetWindowRect` fills `rc`.
    unsafe { GetWindowRect(raw, &mut rc) }.map_err(|e| CaptureError::win("GetWindowRect", e))?;
    Ok(ScreenRect {
        left: rc.left,
        top: rc.top,
        right: rc.right,
        bottom: rc.bottom,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn visible_frame_inset_extracts_win11_resize_borders() {
        let win_rc = ScreenRect {
            left: 100,
            top: 200,
            right: 1194,
            bottom: 927,
        };
        let ext_rc = ScreenRect {
            left: 107,
            top: 200,
            right: 1187,
            bottom: 920,
        };
        assert_eq!(visible_frame_inset(win_rc, ext_rc), [7.0, 0.0, 7.0, 7.0]);
    }

    #[test]
    fn visible_frame_inset_handles_negative_multi_monitor_coords() {
        let win_rc = ScreenRect {
            left: -1200,
            top: -400,
            right: -106,
            bottom: 327,
        };
        let ext_rc = ScreenRect {
            left: -1193,
            top: -400,
            right: -113,
            bottom: 320,
        };
        assert_eq!(visible_frame_inset(win_rc, ext_rc), [7.0, 0.0, 7.0, 7.0]);
    }

    #[test]
    fn visible_window_bounds_errors_cleanly_on_invalid_hwnd() {
        assert!(visible_window_bounds(Hwnd(0x7FFF_DEAD)).is_err());
    }
}
