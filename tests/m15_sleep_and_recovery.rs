use std::time::Duration;

use vitrum::{
    CaptureError, RecoveryBackoff, SLEEP_RESUME_GAP, detect_sleep_resume, is_recoverable_error,
};
use windows::Win32::Graphics::Dxgi::{DXGI_ERROR_ACCESS_LOST, DXGI_ERROR_SESSION_DISCONNECTED};

#[test]
fn m15_recoverable_errors_and_capped_backoff_never_abandon_live_windows() {
    let access_lost = CaptureError::Windows {
        context: "Present1",
        source: windows_core::Error::from_hresult(DXGI_ERROR_ACCESS_LOST),
    };
    let session_disc = CaptureError::Windows {
        context: "Present1",
        source: windows_core::Error::from_hresult(DXGI_ERROR_SESSION_DISCONNECTED),
    };
    let ro_closed = CaptureError::Windows {
        context: "Capture",
        source: windows_core::Error::from_hresult(windows_core::HRESULT(0x8000_0013_u32 as i32)),
    };

    assert!(is_recoverable_error(&access_lost));
    assert!(is_recoverable_error(&session_disc));
    assert!(is_recoverable_error(&ro_closed));
    assert!(is_recoverable_error(&CaptureError::Timeout));
    assert!(!is_recoverable_error(&CaptureError::EmptyRegion));

    let mut b = RecoveryBackoff::default();
    let max_delay = Duration::from_secs(3);
    for _ in 0..20 {
        let d = b.next_delay_capped(max_delay);
        assert!(d >= Duration::from_millis(100) && d <= max_delay);
    }
}

#[test]
fn m15_detect_sleep_resume_distinguishes_normal_ticks_from_suspend() {
    assert!(!detect_sleep_resume(
        Duration::from_millis(100),
        Duration::from_millis(33)
    ));
    assert!(!detect_sleep_resume(
        SLEEP_RESUME_GAP,
        Duration::from_secs(1)
    ));
    assert!(detect_sleep_resume(
        SLEEP_RESUME_GAP + Duration::from_millis(33),
        Duration::from_millis(33),
    ));
}
