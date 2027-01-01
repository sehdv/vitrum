//! What a window that waits for its next attempt reads as once it is back in sight.

use std::sync::atomic::Ordering::SeqCst;

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{SW_HIDE, SW_SHOWMINNOACTIVE, ShowWindow};

use super::engine_window::window_without_renderer;
use super::tests::{STARVED, SWITCH, TestWindow, lock, wait_until};
use super::*;
use crate::visibility::WindowVisibility;

const PATIENT: Duration = Duration::from_secs(20);

/// The window whose attempts fail, with which of `errors`, and how often so far.
static REFUSED: std::sync::Mutex<Option<(isize, usize, u32)>> = std::sync::Mutex::new(None);

/// Called by `attach_renderer` in test builds.
pub(super) fn refuse(hwnd: Hwnd) -> Option<CaptureError> {
    let mut refused = lock(&REFUSED);
    let (_, case, times) = refused.as_mut().filter(|r| r.0 == hwnd.0)?;
    *times += 1;
    Some(errors().swap_remove(*case).0)
}

fn refusals() -> u32 {
    lock(&REFUSED).expect("armed").2
}

/// Each kind of error with what a window that never had glass reads as after it.
fn errors() -> Vec<(CaptureError, WindowStatus)> {
    use WindowStatus::{Fallback, Recovering};
    let code = |code: u32| {
        let error = windows_core::Error::from_hresult(windows_core::HRESULT(code as i32));
        CaptureError::win("test", error)
    };
    vec![
        (CaptureError::Timeout, Recovering),
        // DXGI_ERROR_DEVICE_REMOVED
        (code(0x887A_0005), Recovering),
        (CaptureError::EmptyRegion, Fallback),
        (CaptureError::Unsupported("test"), Fallback),
        // E_ACCESSDENIED
        (code(0x8007_0005), Fallback),
        // E_FAIL
        (code(0x8000_4005), Fallback),
    ]
}

/// One window through every error twice, so that each kind follows another one, and out of sight
/// after each.
#[test]
fn a_waiting_window_reads_by_its_last_failed_attempt() {
    let mut cases = 0;
    for had_glass in [false, true] {
        let mut win = window_without_renderer(0);
        win.had_glass = had_glass;
        for (err, never_had) in errors().iter().chain(errors().iter().rev()) {
            rebuild_failed(&mut win, err);
            let want = if had_glass {
                WindowStatus::Recovering
            } else {
                *never_had
            };
            let retry_at = win.next_recovery_at;
            assert_eq!(win.status, want, "{err}, had glass {had_glass}");
            for hidden in [WindowVisibility::Hidden, WindowVisibility::Occluded] {
                win.status = WindowStatus::Paused(hidden);
                assert_eq!(waiting_status(&win), want, "{err}, had glass {had_glass}");
                assert_eq!(win.next_recovery_at, retry_at);
                cases += 1;
            }
        }
    }
    assert_eq!(cases, 2 * 12 * 2);
}

/// Every error, with and without glass before it, through the running engine: back in sight the
/// window reads as what it is while the attempt that is due is still to come.
#[test]
fn a_window_back_in_sight_reads_by_its_error_before_the_next_attempt() {
    let _switch = lock(&SWITCH);
    let mut cases = 0;
    for had_glass in [false, true] {
        for (case, (err, never_had)) in errors().into_iter().enumerate() {
            let at = format!("{err}, had glass {had_glass}");
            let want = if had_glass {
                WindowStatus::Recovering
            } else {
                never_had
            };
            STARVED.store(0, SeqCst);
            let window = TestWindow::hidden();
            let hwnd = window.hwnd();
            window.show();
            let engine = GlassEngine::default();
            let status = || engine.status(hwnd);
            let paused = || matches!(status(), Some(WindowStatus::Paused(_)));
            if !had_glass {
                *lock(&REFUSED) = Some((hwnd.0, case, 0));
            }
            engine.attach(hwnd, GlassOptions::default());
            if had_glass {
                let running = || status() == Some(WindowStatus::Running);
                assert!(wait_until(PATIENT, running), "{at}: no screen capture");
                *lock(&REFUSED) = Some((hwnd.0, case, 0));
                STARVED.store(hwnd.0, SeqCst);
            }
            // After the sixth refusal the next attempt is 3 s away.
            assert!(wait_until(PATIENT, || refusals() >= 6), "{at}");
            let before = refusals();
            let minimise = case % 2 == usize::from(had_glass);
            let how = if minimise {
                SW_SHOWMINNOACTIVE
            } else {
                SW_HIDE
            };
            // SAFETY: Our own live window, on its own thread.
            let _ = unsafe { ShowWindow(HWND(hwnd.0 as _), how) };
            assert!(wait_until(PATIENT, paused), "{at}: {:?}", status());
            window.show();
            assert!(wait_until(PATIENT, || !paused()), "{at}");
            assert_eq!(status(), Some(want), "{at}, minimised {minimise}");
            assert_eq!(refusals(), before, "{at}, minimised {minimise}");
            cases += 1;
            // Destroyed while it waits in sight, it ends as one that was never out of sight.
            drop(window);
            let gone = || engine.metrics().active_windows == 0;
            assert!(wait_until(PATIENT, gone), "{at}");
            let kept = (want == WindowStatus::Fallback).then_some(want);
            assert_eq!(status(), kept, "{at}");
            *lock(&REFUSED) = None;
            STARVED.store(0, SeqCst);
        }
    }
    assert_eq!(cases, 2 * 6);
}
