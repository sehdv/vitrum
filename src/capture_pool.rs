//! Monitor-keyed capture session deduplication registry for multi-window hosts.

use std::collections::{BTreeMap, BTreeSet};

use crate::types::Hwnd;

/// Cache key identifying a single physical display (`HMONITOR` handle cast to `usize`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SharedCaptureKey {
    /// Raw OS monitor identifier (`HMONITOR` pointer bits).
    pub monitor_id: usize,
}

impl SharedCaptureKey {
    /// Wraps a raw monitor identifier into a typed [`SharedCaptureKey`].
    #[must_use]
    pub const fn new(monitor_id: usize) -> Self {
        Self { monitor_id }
    }
}

/// Coordinates per-monitor WGC capture sharing across multiple `vitrum` windows.
///
/// Multiple translucent glass windows positioned on the same monitor only need one
/// active `MonitorCapture` session plus a combined window-exclusion list, cutting
/// capture GPU/CPU overhead proportionally when apps open many palettes or terminals.
#[derive(Debug, Default)]
pub struct CapturePoolRegistry {
    monitors: BTreeMap<SharedCaptureKey, BTreeSet<isize>>,
}

impl CapturePoolRegistry {
    /// Creates an empty capture pool registry.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers `hwnd` under `monitor_id`.
    ///
    /// Returns `true` when `monitor_id` had no prior windows (caller should start a
    /// capture session for that monitor), and `false` when an existing session can be reused.
    pub fn register_window(&mut self, monitor_id: usize, hwnd: Hwnd) -> bool {
        if monitor_id == 0 || hwnd.0 == 0 {
            return false;
        }
        let key = SharedCaptureKey::new(monitor_id);
        let was_empty = !self.monitors.contains_key(&key);
        self.monitors.entry(key).or_default().insert(hwnd.0);
        was_empty
    }

    /// Removes `hwnd` from `monitor_id`.
    ///
    /// Returns `true` when the last window left `monitor_id` so the shared capture
    /// session can be released cleanly.
    pub fn unregister_window(&mut self, monitor_id: usize, hwnd: Hwnd) -> bool {
        let key = SharedCaptureKey::new(monitor_id);
        let Some(set) = self.monitors.get_mut(&key) else {
            return false;
        };
        set.remove(&hwnd.0);
        if set.is_empty() {
            self.monitors.remove(&key);
            true
        } else {
            false
        }
    }

    /// Moves `hwnd` from `old_monitor_id` to `new_monitor_id` when a window crosses displays.
    ///
    /// Returns `(release_old_session, start_new_session)`.
    pub fn move_window(
        &mut self,
        old_monitor_id: usize,
        new_monitor_id: usize,
        hwnd: Hwnd,
    ) -> (bool, bool) {
        if old_monitor_id == new_monitor_id {
            return (false, false);
        }
        let release_old = if old_monitor_id != 0 {
            self.unregister_window(old_monitor_id, hwnd)
        } else {
            false
        };
        let start_new = self.register_window(new_monitor_id, hwnd);
        (release_old, start_new)
    }

    /// Returns the deduplicated list of `Hwnd` values currently hosted on `monitor_id`.
    #[must_use]
    pub fn excluded_hwnds(&self, monitor_id: usize) -> Vec<Hwnd> {
        let key = SharedCaptureKey::new(monitor_id);
        self.monitors
            .get(&key)
            .map(|set| set.iter().copied().map(Hwnd).collect())
            .unwrap_or_default()
    }

    /// Number of monitors currently requiring an active capture session.
    #[must_use]
    pub fn active_session_count(&self) -> usize {
        self.monitors.len()
    }

    /// Total number of tracked window registrations across all monitors.
    #[must_use]
    pub fn total_windows(&self) -> usize {
        self.monitors.values().map(BTreeSet::len).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_monitor_pool_deduplicates_sessions_and_tracks_moves() {
        let mut pool = CapturePoolRegistry::new();
        let w1 = Hwnd(0x1001);
        let w2 = Hwnd(0x1002);

        assert!(pool.register_window(10, w1));
        assert!(!pool.register_window(10, w2));
        assert_eq!(pool.active_session_count(), 1);
        assert_eq!(pool.excluded_hwnds(10), vec![w1, w2]);

        let (release_old, start_new) = pool.move_window(10, 20, w2);
        assert!(!release_old);
        assert!(start_new);
        assert_eq!(pool.active_session_count(), 2);

        assert!(pool.unregister_window(10, w1));
        assert!(pool.unregister_window(20, w2));
        assert_eq!(pool.active_session_count(), 0);
        assert_eq!(pool.total_windows(), 0);
    }
}
