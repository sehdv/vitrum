//! GPU device-lost detection and exponential backoff recovery policy.

use std::time::Duration;

use windows::Win32::Graphics::Dxgi::{
    DXGI_ERROR_ACCESS_LOST, DXGI_ERROR_DEVICE_HUNG, DXGI_ERROR_DEVICE_REMOVED,
    DXGI_ERROR_DEVICE_RESET, DXGI_ERROR_DRIVER_INTERNAL_ERROR, DXGI_ERROR_SESSION_DISCONNECTED,
};
use windows_core::HRESULT;

use crate::types::CaptureError;

const RO_E_CLOSED_HR: HRESULT = HRESULT(0x8000_0013_u32 as i32);

/// Minimum unexpected time jump beyond the scheduled worker sleep that indicates system sleep/hibernation.
pub const SLEEP_RESUME_GAP: Duration = Duration::from_secs(5);

/// Returns `true` if `err` indicates a recoverable DXGI GPU device removal or reset.
#[must_use]
pub fn is_device_lost(err: &CaptureError) -> bool {
    match err {
        CaptureError::Windows { source, .. } => {
            let code = source.code();
            code == DXGI_ERROR_DEVICE_REMOVED || code == DXGI_ERROR_DEVICE_RESET
        }
        CaptureError::Unsupported(_) | CaptureError::EmptyRegion | CaptureError::Timeout => false,
    }
}

/// Returns `true` if `err` is recoverable by tearing down and recreating the D3D/WGC/DComp session
/// (covers GPU reset/removal, display sleep/session disconnect, access lost, WinRT closed, and timeouts).
#[must_use]
pub fn is_recoverable_error(err: &CaptureError) -> bool {
    match err {
        CaptureError::Windows { source, .. } => {
            let code = source.code();
            code == DXGI_ERROR_DEVICE_REMOVED
                || code == DXGI_ERROR_DEVICE_RESET
                || code == DXGI_ERROR_DEVICE_HUNG
                || code == DXGI_ERROR_DRIVER_INTERNAL_ERROR
                || code == DXGI_ERROR_ACCESS_LOST
                || code == DXGI_ERROR_SESSION_DISCONNECTED
                || code == RO_E_CLOSED_HR
        }
        CaptureError::Timeout => true,
        CaptureError::Unsupported(_) | CaptureError::EmptyRegion => false,
    }
}

/// Returns `true` when wall-clock time across a worker loop iteration jumped by at least
/// [`SLEEP_RESUME_GAP`] past `expected_sleep`, indicating OS sleep/hibernate or display suspend.
#[must_use]
pub fn detect_sleep_resume(loop_elapsed: Duration, expected_sleep: Duration) -> bool {
    loop_elapsed >= expected_sleep.saturating_add(SLEEP_RESUME_GAP)
}

/// Bounded exponential backoff tracker for GPU device-lost recovery.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RecoveryBackoff {
    attempts: u32,
    max_attempts: u32,
}

impl Default for RecoveryBackoff {
    fn default() -> Self {
        Self::new(5)
    }
}

impl RecoveryBackoff {
    /// Creates a backoff tracker allowing up to `max_attempts` consecutive recoveries.
    #[must_use]
    pub const fn new(max_attempts: u32) -> Self {
        Self {
            attempts: 0,
            max_attempts,
        }
    }

    /// Records a failure and returns the delay before the next retry, or `None` if exhausted.
    pub fn next_delay(&mut self) -> Option<Duration> {
        if self.attempts >= self.max_attempts {
            return None;
        }
        let shift = self.attempts.min(5);
        self.attempts += 1;
        Some(Duration::from_millis(100u64 << shift))
    }

    /// Records a failure and returns the delay before the next retry, escalating up to `max_delay`
    /// without ever permanently giving up on a live window (suitable for sleep/display-off recovery).
    pub fn next_delay_capped(&mut self, max_delay: Duration) -> Duration {
        let shift = self.attempts.min(5);
        self.attempts = self.attempts.saturating_add(1);
        Duration::from_millis(100u64 << shift).min(max_delay.max(Duration::from_millis(100)))
    }

    /// Resets the retry counter after a successful render.
    pub fn reset(&mut self) {
        self.attempts = 0;
    }

    /// Returns the number of consecutive failed attempts so far.
    #[must_use]
    pub const fn attempts(&self) -> u32 {
        self.attempts
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_device_lost_detects_dxgi_removed_and_reset() {
        let removed = CaptureError::win(
            "Present",
            windows_core::Error::from_hresult(DXGI_ERROR_DEVICE_REMOVED),
        );
        let reset = CaptureError::win(
            "Present",
            windows_core::Error::from_hresult(DXGI_ERROR_DEVICE_RESET),
        );
        assert!(is_device_lost(&removed));
        assert!(is_device_lost(&reset));
        assert!(!is_device_lost(&CaptureError::Timeout));
    }

    #[test]
    fn recovery_backoff_escalates_exhausts_and_resets() {
        let mut b = RecoveryBackoff::new(3);
        assert_eq!(b.next_delay(), Some(Duration::from_millis(100)));
        assert_eq!(b.next_delay(), Some(Duration::from_millis(200)));
        assert_eq!(b.next_delay(), Some(Duration::from_millis(400)));
        assert_eq!(b.next_delay(), None);
        b.reset();
        assert_eq!(b.attempts(), 0);
        assert_eq!(b.next_delay(), Some(Duration::from_millis(100)));
    }

    #[test]
    fn sleep_recovery_handles_session_disconnect_capped_backoff_and_wake_gaps() {
        let lost = CaptureError::win(
            "Present",
            windows_core::Error::from_hresult(DXGI_ERROR_ACCESS_LOST),
        );
        let closed =
            CaptureError::win("Capture", windows_core::Error::from_hresult(RO_E_CLOSED_HR));
        assert!(is_recoverable_error(&lost));
        assert!(is_recoverable_error(&closed));
        assert!(is_recoverable_error(&CaptureError::Timeout));
        assert!(!is_recoverable_error(&CaptureError::EmptyRegion));

        let mut backoff = RecoveryBackoff::default();
        for expected_ms in [100, 200, 400, 800, 1600, 3000, 3000, 3000] {
            assert_eq!(
                backoff.next_delay_capped(Duration::from_secs(3)),
                Duration::from_millis(expected_ms)
            );
        }

        assert!(!detect_sleep_resume(
            Duration::from_millis(40),
            Duration::from_millis(33)
        ));
        assert!(detect_sleep_resume(
            Duration::from_secs(6),
            Duration::from_millis(33)
        ));
    }
}
