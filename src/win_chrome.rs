//! Windows 11 DWM frame chrome helpers (corner rounding, immersive dark titlebar, border removal).

use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Dwm::{
    DWM_WINDOW_CORNER_PREFERENCE, DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE,
    DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DEFAULT,
    DWMWCP_DONOTROUND, DWMWCP_ROUND, DWMWCP_ROUNDSMALL, DwmSetWindowAttribute,
};
use windows::Win32::UI::WindowsAndMessaging::IsWindow;
use windows_core::BOOL;

use crate::types::Hwnd;

/// Native Windows 11 window corner rounding style applied through DWM.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WindowCornerPref {
    /// Let DWM select its platform default corner style.
    #[default]
    Default,
    /// Crisp square corners.
    DoNotRound,
    /// Standard Windows 11 rounded corners.
    Round,
    /// Subtle small-radius rounded corners (e.g., menus and floating HUD cards).
    RoundSmall,
}

impl WindowCornerPref {
    /// Converts into the corresponding Win32 `DWM_WINDOW_CORNER_PREFERENCE` constant.
    #[must_use]
    pub const fn to_dwm(self) -> DWM_WINDOW_CORNER_PREFERENCE {
        match self {
            Self::Default => DWMWCP_DEFAULT,
            Self::DoNotRound => DWMWCP_DONOTROUND,
            Self::Round => DWMWCP_ROUND,
            Self::RoundSmall => DWMWCP_ROUNDSMALL,
        }
    }
}

fn validate_live_hwnd(hwnd: Hwnd) -> Result<HWND, String> {
    if hwnd.0 == 0 {
        return Err("cannot configure DWM chrome on null HWND".to_string());
    }
    let win_hwnd = HWND(hwnd.0 as *mut std::ffi::c_void);
    // SAFETY: `IsWindow` safely validates any pointer-sized HWND value.
    let valid = unsafe { IsWindow(Some(win_hwnd)).as_bool() };
    if !valid {
        return Err(format!("HWND 0x{:x} is not a live window", hwnd.0));
    }
    Ok(win_hwnd)
}

/// Applies the Windows 11 `DWMWA_WINDOW_CORNER_PREFERENCE` attribute to `hwnd`.
pub fn set_window_corner_preference(hwnd: Hwnd, pref: WindowCornerPref) -> Result<(), String> {
    let win_hwnd = validate_live_hwnd(hwnd)?;
    let dwm_pref = pref.to_dwm();
    // SAFETY: `win_hwnd` is validated live and `dwm_pref` points to a fixed-size `DWM_WINDOW_CORNER_PREFERENCE`.
    unsafe {
        DwmSetWindowAttribute(
            win_hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            (&dwm_pref as *const DWM_WINDOW_CORNER_PREFERENCE).cast(),
            std::mem::size_of::<DWM_WINDOW_CORNER_PREFERENCE>() as u32,
        )
    }
    .map_err(|e| format!("DwmSetWindowAttribute(CORNER_PREFERENCE) failed: {e}"))
}

/// Toggles `DWMWA_USE_IMMERSIVE_DARK_MODE` on `hwnd` so system titlebar chrome follows tone.
pub fn set_immersive_dark_mode(hwnd: Hwnd, dark: bool) -> Result<(), String> {
    let win_hwnd = validate_live_hwnd(hwnd)?;
    let flag = BOOL::from(dark);
    // SAFETY: `win_hwnd` is validated live and `flag` points to a Win32 `BOOL` (4 bytes).
    unsafe {
        DwmSetWindowAttribute(
            win_hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            (&flag as *const BOOL).cast(),
            std::mem::size_of::<BOOL>() as u32,
        )
    }
    .map_err(|e| format!("DwmSetWindowAttribute(IMMERSIVE_DARK_MODE) failed: {e}"))
}

/// Removes the default 1 px DWM border ring around `hwnd` using `DWMWA_COLOR_NONE`.
pub fn set_window_border_none(hwnd: Hwnd) -> Result<(), String> {
    let win_hwnd = validate_live_hwnd(hwnd)?;
    let border_none = DWMWA_COLOR_NONE;
    // SAFETY: `win_hwnd` is validated live and `border_none` points to a `u32` color value.
    unsafe {
        DwmSetWindowAttribute(
            win_hwnd,
            DWMWA_BORDER_COLOR,
            (&border_none as *const u32).cast(),
            std::mem::size_of::<u32>() as u32,
        )
    }
    .map_err(|e| format!("DwmSetWindowAttribute(BORDER_COLOR) failed: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corner_preference_maps_all_variants() {
        assert_eq!(WindowCornerPref::Default.to_dwm(), DWMWCP_DEFAULT);
        assert_eq!(WindowCornerPref::DoNotRound.to_dwm(), DWMWCP_DONOTROUND);
        assert_eq!(WindowCornerPref::Round.to_dwm(), DWMWCP_ROUND);
        assert_eq!(WindowCornerPref::RoundSmall.to_dwm(), DWMWCP_ROUNDSMALL);
    }

    #[test]
    fn dwm_chrome_helpers_reject_null_and_invalid_hwnds() {
        let null_hwnd = Hwnd(0);
        assert!(set_window_corner_preference(null_hwnd, WindowCornerPref::Round).is_err());
        assert!(set_immersive_dark_mode(null_hwnd, true).is_err());
        assert!(set_window_border_none(null_hwnd).is_err());
    }
}
