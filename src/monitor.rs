//! Monitor-hop and display-bounds change detection for multi-monitor glass windows.

use std::ffi::c_void;

use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromWindow,
};

use crate::types::{Hwnd, ScreenRect};

/// Opaque monitor identity + bounds snapshot used to detect monitor hops and resolution changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MonitorSnapshot {
    pub handle: isize,
    pub rect: ScreenRect,
}

/// Queries the monitor handle and bounds currently containing `hwnd`.
#[must_use]
pub fn query_window_monitor(hwnd: Hwnd) -> Option<MonitorSnapshot> {
    let raw = HWND(hwnd.0 as *mut c_void);
    // SAFETY: `MonitorFromWindow` accepts any HWND and falls back to the primary monitor.
    let hmon = unsafe { MonitorFromWindow(raw, MONITOR_DEFAULTTOPRIMARY) };
    if hmon.is_invalid() {
        return None;
    }
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: `info.cbSize` is initialized and `hmon` is valid.
    if !unsafe { GetMonitorInfoW(hmon, &mut info) }.as_bool() {
        return None;
    }
    Some(MonitorSnapshot {
        handle: hmon.0 as isize,
        rect: ScreenRect {
            left: info.rcMonitor.left,
            top: info.rcMonitor.top,
            right: info.rcMonitor.right,
            bottom: info.rcMonitor.bottom,
        },
    })
}

/// Tracks a window's active monitor and reports when it hops monitors or changes resolution.
#[derive(Debug, Clone, Copy, Default)]
pub struct MonitorTracker {
    last: Option<MonitorSnapshot>,
}

impl MonitorTracker {
    /// Creates a tracker initialized with an optional [`MonitorSnapshot`].
    #[must_use]
    pub const fn new(initial: Option<MonitorSnapshot>) -> Self {
        Self { last: initial }
    }

    /// Updates with a newly queried snapshot. Returns `true` if the monitor handle or bounds changed.
    pub fn update(&mut self, current: MonitorSnapshot) -> bool {
        let changed = self.last.is_some_and(|prev| prev != current);
        self.last = Some(current);
        changed
    }

    /// Returns the last recorded [`MonitorSnapshot`].
    #[must_use]
    pub const fn current(&self) -> Option<MonitorSnapshot> {
        self.last
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn monitor_tracker_detects_monitor_hop_and_resolution_change() {
        let m1 = MonitorSnapshot {
            handle: 1,
            rect: ScreenRect::from_xywh(0, 0, 1920, 1080),
        };
        let m2 = MonitorSnapshot {
            handle: 2,
            rect: ScreenRect::from_xywh(1920, 0, 2560, 1440),
        };
        let m2_resized = MonitorSnapshot {
            handle: 2,
            rect: ScreenRect::from_xywh(1920, 0, 3840, 2160),
        };

        let mut tracker = MonitorTracker::new(None);
        assert!(!tracker.update(m1));
        assert!(!tracker.update(m1));
        assert!(tracker.update(m2));
        assert!(tracker.update(m2_resized));
        assert_eq!(tracker.current(), Some(m2_resized));
    }
}
