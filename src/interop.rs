//! Ergonomic window-handle interop trait for GPUI, `winit`, Tauri, and raw Win32 hosts.

use std::ffi::c_void;
use std::num::NonZeroIsize;

use crate::types::Hwnd;
#[cfg(feature = "raw-window-handle")]
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

/// Trait implemented by any window handle type that can yield a Win32 [`Hwnd`].
pub trait HasRawHwnd {
    /// Returns the underlying Win32 window handle, or `None` if null/unavailable.
    fn raw_hwnd(&self) -> Option<Hwnd>;
}

impl HasRawHwnd for Hwnd {
    fn raw_hwnd(&self) -> Option<Hwnd> {
        Hwnd::new(self.0)
    }
}

impl HasRawHwnd for isize {
    fn raw_hwnd(&self) -> Option<Hwnd> {
        Hwnd::new(*self)
    }
}

impl HasRawHwnd for NonZeroIsize {
    fn raw_hwnd(&self) -> Option<Hwnd> {
        Some(Hwnd(self.get()))
    }
}

impl HasRawHwnd for *mut c_void {
    fn raw_hwnd(&self) -> Option<Hwnd> {
        Hwnd::new(*self as isize)
    }
}

impl HasRawHwnd for windows::Win32::Foundation::HWND {
    fn raw_hwnd(&self) -> Option<Hwnd> {
        Hwnd::new(self.0 as isize)
    }
}

/// Any window type that implements `raw-window-handle`'s `HasWindowHandle`, as a [`HasRawHwnd`].
///
/// Gives `None` for a handle of another platform, or when the window has none to give.
#[cfg(feature = "raw-window-handle")]
pub struct WindowOf<'a, W: HasWindowHandle + ?Sized>(pub &'a W);

#[cfg(feature = "raw-window-handle")]
impl<W: HasWindowHandle + ?Sized> HasRawHwnd for WindowOf<'_, W> {
    fn raw_hwnd(&self) -> Option<Hwnd> {
        match self.0.window_handle().ok()?.as_raw() {
            RawWindowHandle::Win32(handle) => Hwnd::new(handle.hwnd.get()),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn has_raw_hwnd_converts_isize_nonzero_ptr_and_win32_hwnd() {
        assert_eq!(0isize.raw_hwnd(), None);
        assert_eq!(0x1234isize.raw_hwnd(), Some(Hwnd(0x1234)));

        let nz = NonZeroIsize::new(0x5678).expect("non-zero");
        assert_eq!(nz.raw_hwnd(), Some(Hwnd(0x5678)));

        let null_ptr: *mut c_void = std::ptr::null_mut();
        assert_eq!(null_ptr.raw_hwnd(), None);

        let raw = windows::Win32::Foundation::HWND(0x9ABC as *mut c_void);
        assert_eq!(raw.raw_hwnd(), Some(Hwnd(0x9ABC)));
    }
}
