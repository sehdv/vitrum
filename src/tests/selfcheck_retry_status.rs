//! The status of a window whose attempt failed, with and without glass before, and the
//! fallback picture for a window that is kept (child module of `engine`).

use std::sync::atomic::{AtomicBool, Ordering::SeqCst};

use windows::Win32::UI::WindowsAndMessaging::{SW_HIDE, ShowWindow};
use windows_core::HRESULT;

use super::engine_window::window_without_renderer;
use super::tests::{STARVED, SWITCH, TestWindow, lock, wait_until};
use super::*;
use crate::visibility::WindowVisibility;

const PATIENT: Duration = Duration::from_secs(20);

type Failure = fn() -> CaptureError;

fn code(code: u32) -> CaptureError {
    let code = HRESULT(code as i32);
    CaptureError::win("test", windows_core::Error::from_hresult(code))
}

/// Each error, and what a window that never had glass reads as after it.
const ERRORS: [(Failure, WindowStatus); 13] = {
    use WindowStatus::{Fallback, Recovering};
    [
        (|| CaptureError::Timeout, Recovering),
        (|| code(0x887A_0005), Recovering), // DEVICE_REMOVED
        (|| code(0x887A_0007), Recovering), // DEVICE_RESET
        (|| code(0x887A_0006), Recovering), // DEVICE_HUNG
        (|| code(0x887A_0020), Recovering), // DRIVER_INTERNAL_ERROR
        (|| code(0x887A_0026), Recovering), // ACCESS_LOST
        (|| code(0x887A_0028), Recovering), // SESSION_DISCONNECTED
        (|| code(0x8000_0013), Recovering), // RO_E_CLOSED
        (|| CaptureError::EmptyRegion, Fallback),
        (|| CaptureError::Unsupported("test"), Fallback),
        (|| code(0x8898_0800), Fallback), // already composed
        (|| code(0x8000_4005), Fallback), // E_FAIL
        (|| code(0x8007_0005), Fallback), // E_ACCESSDENIED
    ]
};

/// Windows whose attempts fail: with what, how often so far, and whether only the capture does.
static REFUSED: std::sync::Mutex<Vec<(isize, Failure, u32, bool)>> =
    std::sync::Mutex::new(Vec::new());

/// Called by `attach_renderer` in test builds.
pub(super) fn refuse(hwnd: Hwnd) -> Option<CaptureError> {
    let (err, capture_only) = {
        let mut refused = lock(&REFUSED);
        let (_, err, times, capture_only) = refused.iter_mut().find(|r| r.0 == hwnd.0)?;
        *times += 1;
        (*err, *capture_only)
    };
    if capture_only {
        // The attempt goes on and meets the error where the capture is made.
        CAPTURE_FAILS.set(Some(err));
        return None;
    }
    Some(err())
}

fn arm_at(hwnd: Hwnd, err: Failure, capture_only: bool) {
    disarm(hwnd);
    lock(&REFUSED).push((hwnd.0, err, 0, capture_only));
}

/// Every attempt fails, also one over a picture.
fn arm(hwnd: Hwnd, err: Failure) {
    arm_at(hwnd, err, false);
}

/// Only the screen capture fails, so a fallback picture still works.
fn arm_capture(hwnd: Hwnd, err: Failure) {
    arm_at(hwnd, err, true);
}

fn disarm(hwnd: Hwnd) {
    lock(&REFUSED).retain(|r| r.0 != hwnd.0);
}

fn refusals(hwnd: Hwnd) -> u32 {
    let refused = lock(&REFUSED);
    refused.iter().find(|r| r.0 == hwnd.0).map_or(0, |r| r.2)
}

fn hide(window: &TestWindow) {
    let raw = windows::Win32::Foundation::HWND(window.hwnd().0 as _);
    // SAFETY: Our own live window, on its own thread.
    let _ = unsafe { ShowWindow(raw, SW_HIDE) };
}

/// Waits for `more` further refusals and then for `want`; until then the status is
/// never anything but `want` or one of `before`.
fn keeps_reading(
    engine: &GlassEngine,
    hwnd: Hwnd,
    more: u32,
    want: WindowStatus,
    before: fn(WindowStatus) -> bool,
) {
    let until = refusals(hwnd) + more;
    let mut wrong = None;
    let done = wait_until(PATIENT, || {
        let enough = refusals(hwnd) >= until;
        let seen = engine.status(hwnd);
        wrong = wrong.or(seen.filter(|&s| s != want && !before(s)));
        wrong.is_some() || (enough && seen == Some(want))
    });
    assert_eq!(wrong, None, "wanted {want:?}");
    assert!(done, "no {want:?}: {:?}", engine.status(hwnd));
}

fn paused(status: WindowStatus) -> bool {
    matches!(status, WindowStatus::Paused(_))
}

fn hidden_away(engine: &GlassEngine, window: &TestWindow) {
    hide(window);
    assert!(wait_until(PATIENT, || engine
        .status(window.hwnd())
        .is_some_and(paused)));
}

fn red() -> BackdropImage {
    BackdropImage::solid([200, 0, 0])
}

/// One window through every error twice, so that each kind follows another one.
#[test]
fn a_failed_rebuild_reads_as_recovering_once_there_was_glass() {
    use WindowStatus::{Fallback, Paused, Recovering, Running};
    let starts = [
        Running,
        Recovering,
        Fallback,
        Paused(WindowVisibility::Hidden),
    ];
    let mut cases = 0;
    for had_glass in [false, true] {
        for start in starts {
            let mut win = window_without_renderer(0);
            win.had_glass = had_glass;
            win.status = start;
            let delays = [100, 200, 400, 800, 1600]
                .into_iter()
                .chain(std::iter::repeat(3000));
            for ((err, never_had), delay) in ERRORS.iter().cycle().zip(delays).take(26) {
                let before = Instant::now();
                rebuild_failed(&mut win, &err());
                let want = if had_glass { Recovering } else { *never_had };
                let at = format!("{}, had glass {had_glass}, from {start:?}", err());
                assert_eq!(win.status, want, "{at}");
                assert_eq!(win.had_glass, had_glass, "{at}");
                let delay = Duration::from_millis(delay);
                let retry_at = win.next_recovery_at.expect("a retry");
                assert!(retry_at >= before + delay, "{at}");
                assert!(retry_at <= Instant::now() + delay, "{at}");
                cases += 1;
            }
        }
    }
    assert_eq!(cases, 2 * 4 * 26);
}

/// Every error, shown and hidden, in one worker; then a picture set late, and two windows
/// destroyed before it.
#[test]
fn a_window_that_never_had_glass_reads_by_its_error_and_takes_a_late_picture() {
    let engine = GlassEngine::default();
    let mut windows = Vec::new();
    for (err, want) in ERRORS {
        for shown in [true, false] {
            let window = TestWindow::hidden();
            let hwnd = window.hwnd();
            if shown {
                window.show();
            }
            arm_capture(hwnd, err);
            engine.attach(hwnd, GlassOptions::default());
            if !shown {
                assert!(wait_until(PATIENT, || engine
                    .status(hwnd)
                    .is_some_and(paused)));
                window.show();
            }
            windows.push((Some(window), hwnd, err, want));
        }
    }
    assert_eq!(windows.len(), 26);

    assert!(wait_until(PATIENT, || {
        let mut all = true;
        for (_, hwnd, err, want) in &windows {
            let times = refusals(*hwnd);
            let seen = engine.status(*hwnd);
            let fine = seen.is_none_or(|s| s == *want || paused(s));
            assert!(fine, "{}: {seen:?}", err());
            all &= times >= 3 && seen == Some(*want);
        }
        all
    }));

    // The first window that fails for good, and the first that does not.
    let gone = [windows[16].1, windows[0].1];
    windows[16].0 = None;
    windows[0].0 = None;
    assert!(wait_until(PATIENT, || engine.metrics().active_windows == 24));
    let left = [Some(WindowStatus::Fallback), None];
    let asked = gone.map(refusals);

    engine.set_fallback_image(Some(red()));
    let targets: Vec<u32> = windows.iter().map(|w| refusals(w.1) + 2).collect();
    assert!(wait_until(PATIENT, || {
        let mut all = true;
        for ((window, hwnd, err, want), target) in windows.iter().zip(&targets) {
            if window.is_none() {
                continue;
            }
            let takes = *want == WindowStatus::Fallback;
            let times = refusals(*hwnd);
            let seen = engine.status(*hwnd).expect("kept");
            if takes && seen == WindowStatus::Running {
                continue;
            }
            assert_eq!(seen, *want, "{}", err());
            all &= !takes && times >= *target;
        }
        all
    }));
    assert_eq!(gone.map(|hwnd| engine.status(hwnd)), left);
    assert_eq!(gone.map(refusals), asked, "tried after it was destroyed");
    for (_, hwnd, ..) in &windows {
        disarm(*hwnd);
    }
}

static STALLED: AtomicBool = AtomicBool::new(false);

/// The first call stalls long enough for the worker to take it for a system sleep.
fn stall_once() -> CaptureError {
    if !STALLED.swap(true, SeqCst) {
        thread::sleep(crate::recovery::SLEEP_RESUME_GAP + Duration::from_millis(200));
    }
    CaptureError::EmptyRegion
}

/// Glass from the attach and glass from a rebuild by the loop, then lost in every way a test
/// can cause. Needs screen capture.
#[test]
fn a_window_that_had_glass_reads_recovering_until_attached_again() {
    let _switch = lock(&SWITCH);
    let for_good: Failure = || CaptureError::Unsupported("test");
    let running = |s| s == WindowStatus::Running;
    for shown in [true, false] {
        STARVED.store(0, SeqCst);
        let window = TestWindow::hidden();
        let hwnd = window.hwnd();
        if shown {
            window.show();
        }
        let engine = GlassEngine::default();
        engine.attach(hwnd, GlassOptions::default());
        if !shown {
            assert!(wait_until(PATIENT, || engine
                .status(hwnd)
                .is_some_and(paused)));
            window.show();
        }
        assert!(
            wait_until(PATIENT, || engine.status(hwnd)
                == Some(WindowStatus::Running)),
            "no screen capture"
        );

        // Lost by the render path.
        arm(hwnd, for_good);
        STARVED.store(hwnd.0, SeqCst);
        keeps_reading(&engine, hwnd, 3, WindowStatus::Recovering, running);
        STARVED.store(0, SeqCst);

        hidden_away(&engine, &window);
        window.show();
        keeps_reading(&engine, hwnd, 2, WindowStatus::Recovering, paused);

        if shown {
            // After a system sleep.
            let other = TestWindow::hidden();
            other.show();
            arm(other.hwnd(), stall_once);
            engine.attach(other.hwnd(), GlassOptions::default());
            assert!(wait_until(PATIENT, || STALLED.load(SeqCst)));
            keeps_reading(&engine, hwnd, 2, WindowStatus::Recovering, |_| false);
            engine.detach(other.hwnd());
            disarm(other.hwnd());
        }

        // A picture is for an error that stays, not for one that a retry may put right.
        arm_capture(hwnd, || CaptureError::Timeout);
        engine.set_fallback_image(Some(red()));
        keeps_reading(&engine, hwnd, 2, WindowStatus::Recovering, |_| false);
        arm_capture(hwnd, for_good);
        assert!(wait_until(PATIENT, || {
            let seen = engine.status(hwnd).expect("kept");
            assert!(
                running(seen) || seen == WindowStatus::Recovering,
                "{seen:?}"
            );
            running(seen)
        }));

        // A new attach starts over.
        engine.set_fallback_image(None);
        if !shown {
            hidden_away(&engine, &window);
        }
        arm(hwnd, for_good);
        engine.attach(hwnd, GlassOptions::default());
        window.show();
        keeps_reading(&engine, hwnd, 2, WindowStatus::Fallback, |s| {
            paused(s) || s == WindowStatus::Recovering || s == WindowStatus::Running
        });
        disarm(hwnd);
    }
}
