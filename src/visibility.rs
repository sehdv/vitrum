//! Window visibility, minimize, DWM cloak, and Z-order occlusion checks so unseen
//! glass windows cost zero GPU and capture work.

use std::ffi::c_void;

use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows::Win32::UI::WindowsAndMessaging::{
    GW_HWNDPREV, GWL_EXSTYLE, GetForegroundWindow, GetWindow, GetWindowLongW, GetWindowRect,
    IsIconic, IsWindow, IsWindowVisible, WS_EX_LAYERED, WS_EX_NOREDIRECTIONBITMAP,
};

use crate::types::{Hwnd, ScreenRect};

/// Visibility classification of a window for cost-control scheduling.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowVisibility {
    /// Window handle is no longer valid (closed/destroyed).
    Destroyed,
    /// Window is hidden, minimized, cloaked (e.g. another virtual desktop), or zero-sized.
    Hidden,
    /// Window is completely covered by an opaque window above it in Z-order.
    Occluded,
    /// Window is visible in the background (not foreground).
    VisibleBackground,
    /// Window is visible and currently the active foreground window.
    VisibleForeground,
}

impl WindowVisibility {
    /// Returns `true` if the window can actually be seen on screen and needs glass rendering.
    #[must_use]
    pub const fn is_rendered(self) -> bool {
        matches!(self, Self::VisibleBackground | Self::VisibleForeground)
    }
}

/// Returns `true` if `cover` completely contains `target` (both non-empty).
#[must_use]
pub const fn rect_fully_covers(cover: ScreenRect, target: ScreenRect) -> bool {
    if target.width() == 0 || target.height() == 0 {
        return false;
    }
    cover.left <= target.left
        && cover.top <= target.top
        && cover.right >= target.right
        && cover.bottom >= target.bottom
}

/// Inspects a live Win32 `HWND` to determine whether it is visible, foreground, hidden, or occluded.
#[must_use]
pub fn inspect_window_visibility(hwnd: Hwnd) -> WindowVisibility {
    let raw = HWND(hwnd.0 as *mut c_void);
    // SAFETY: `IsWindow` safely validates any HWND value.
    if !unsafe { IsWindow(Some(raw)) }.as_bool() {
        return WindowVisibility::Destroyed;
    }
    // SAFETY: `raw` is a valid HWND.
    if !unsafe { IsWindowVisible(raw) }.as_bool() || unsafe { IsIconic(raw) }.as_bool() {
        return WindowVisibility::Hidden;
    }
    if is_dwm_cloaked(raw) {
        return WindowVisibility::Hidden;
    }

    let mut rc = RECT::default();
    // SAFETY: `raw` is a valid HWND.
    if unsafe { GetWindowRect(raw, &mut rc) }.is_err() {
        return WindowVisibility::Hidden;
    }
    let target = ScreenRect {
        left: rc.left,
        top: rc.top,
        right: rc.right,
        bottom: rc.bottom,
    };
    if target.width() == 0 || target.height() == 0 {
        return WindowVisibility::Hidden;
    }

    if is_fully_occluded(raw, target) {
        return WindowVisibility::Occluded;
    }

    // SAFETY: `GetForegroundWindow` has no preconditions.
    let fg = unsafe { GetForegroundWindow() };
    if fg == raw {
        WindowVisibility::VisibleForeground
    } else {
        WindowVisibility::VisibleBackground
    }
}

fn is_dwm_cloaked(hwnd: HWND) -> bool {
    let mut cloaked: u32 = 0;
    // SAFETY: `cloaked` is a valid 4-byte out buffer matching `DWMWA_CLOAKED`.
    let hr = unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            (&mut cloaked as *mut u32).cast::<c_void>(),
            std::mem::size_of::<u32>() as u32,
        )
    };
    hr.is_ok() && cloaked != 0
}

/// Walks windows above `hwnd` in Z-order (up to 64 steps) and returns `true` if a single
/// visible, uncloaked, opaque window completely covers `target`.
fn is_fully_occluded(hwnd: HWND, target: ScreenRect) -> bool {
    let mut cur = hwnd;
    for _ in 0..64 {
        // SAFETY: `GetWindow(GW_HWNDPREV)` walks up the Z-order safely.
        let Ok(prev) = (unsafe { GetWindow(cur, GW_HWNDPREV) }) else {
            return false;
        };
        if prev.0.is_null() {
            return false;
        }
        cur = prev;

        // SAFETY: `cur` is a valid window handle returned by `GetWindow`.
        if !unsafe { IsWindowVisible(cur) }.as_bool() || unsafe { IsIconic(cur) }.as_bool() {
            continue;
        }
        if is_dwm_cloaked(cur) {
            continue;
        }
        // Skip layered / DirectComposition translucent windows that may be see-through.
        // SAFETY: `GetWindowLongW` reads extended styles of a valid HWND.
        let ex = unsafe { GetWindowLongW(cur, GWL_EXSTYLE) } as u32;
        if (ex & (WS_EX_LAYERED.0 | WS_EX_NOREDIRECTIONBITMAP.0)) != 0 {
            continue;
        }

        let mut rc = RECT::default();
        // SAFETY: `cur` is a valid HWND.
        if unsafe { GetWindowRect(cur, &mut rc) }.is_ok() {
            let cover = ScreenRect {
                left: rc.left,
                top: rc.top,
                right: rc.right,
                bottom: rc.bottom,
            };
            if rect_fully_covers(cover, target) {
                return true;
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rect_fully_covers_checks_containment_and_non_empty_target() {
        let target = ScreenRect::from_xywh(100, 100, 400, 300);
        let bigger = ScreenRect::from_xywh(0, 0, 1920, 1080);
        let partial = ScreenRect::from_xywh(200, 100, 400, 300);
        let empty = ScreenRect::from_xywh(100, 100, 0, 0);

        assert!(rect_fully_covers(bigger, target));
        assert!(rect_fully_covers(target, target));
        assert!(!rect_fully_covers(partial, target));
        assert!(!rect_fully_covers(bigger, empty));
    }

    #[test]
    fn visibility_is_rendered_only_when_visible() {
        assert!(!WindowVisibility::Destroyed.is_rendered());
        assert!(!WindowVisibility::Hidden.is_rendered());
        assert!(!WindowVisibility::Occluded.is_rendered());
        assert!(WindowVisibility::VisibleBackground.is_rendered());
        assert!(WindowVisibility::VisibleForeground.is_rendered());
    }

    #[test]
    fn inspect_window_visibility_reports_destroyed_for_invalid_hwnd() {
        let invalid = Hwnd::new(0x7FFF_0001).expect("non-zero");
        assert_eq!(
            inspect_window_visibility(invalid),
            WindowVisibility::Destroyed
        );
    }
}
