//! A failed attach is tried again (child module of `engine`, so it reaches the worker's parts).

use std::sync::atomic::Ordering::SeqCst;

use windows::Win32::Graphics::Dxgi::{
    DXGI_ERROR_ACCESS_LOST, DXGI_ERROR_DEVICE_HUNG, DXGI_ERROR_DEVICE_REMOVED,
    DXGI_ERROR_DEVICE_RESET, DXGI_ERROR_DRIVER_INTERNAL_ERROR, DXGI_ERROR_SESSION_DISCONNECTED,
};
use windows_core::HRESULT;

use super::tests::{
    Lenses, PROBE, PROBED, STARVED, SWITCH, TestWindow, handle, lock, renderer_with, wait_until,
};
use super::*;

const PATIENT: Duration = Duration::from_secs(10);
/// Longer than the longest delay between two attempts.
const PAST_A_RETRY: Duration = Duration::from_millis(3500);

/// A shown window and the renderer that keeps every other one off it.
/// `None` without capture on this machine.
fn blocked() -> Option<(TestWindow, GlassRenderer)> {
    let window = TestWindow::hidden();
    window.show();
    let blocker = renderer_with(window.hwnd(), GlassOptions::default(), &[None; MAX_LENSES]);
    Some((window, blocker.ok()?))
}

/// An engine whose attach of `window` has just failed.
fn failing(window: &TestWindow) -> GlassEngine {
    let engine = GlassEngine::default();
    engine.attach(window.hwnd(), GlassOptions::default());
    assert!(wait_until(PATIENT, || engine
        .status(window.hwnd())
        .is_some()));
    assert_eq!(engine.status(window.hwnd()), Some(WindowStatus::Fallback));
    engine
}

fn runs(engine: &GlassEngine, hwnd: Hwnd) -> bool {
    wait_until(PATIENT, || {
        engine.status(hwnd) == Some(WindowStatus::Running)
    })
}

#[test]
fn only_a_recoverable_error_reads_as_recovering() {
    let code = |code: HRESULT| CaptureError::win("test", windows_core::Error::from_hresult(code));
    let recovering = [
        DXGI_ERROR_DEVICE_REMOVED,
        DXGI_ERROR_DEVICE_RESET,
        DXGI_ERROR_DEVICE_HUNG,
        DXGI_ERROR_DRIVER_INTERNAL_ERROR,
        DXGI_ERROR_ACCESS_LOST,
        DXGI_ERROR_SESSION_DISCONNECTED,
        HRESULT(0x8000_0013_u32 as i32), // RO_E_CLOSED
    ];
    // Already composed, E_FAIL, E_ACCESSDENIED, and success as an error.
    let fallback = [0x8898_0800_u32, 0x8000_4005, 0x8007_0005, 0];
    let cases = recovering
        .map(|c| (code(c), WindowStatus::Recovering))
        .into_iter()
        .chain(fallback.map(|c| (code(HRESULT(c as i32)), WindowStatus::Fallback)))
        .chain([
            (CaptureError::Timeout, WindowStatus::Recovering),
            (CaptureError::EmptyRegion, WindowStatus::Fallback),
            (CaptureError::Unsupported("test"), WindowStatus::Fallback),
        ]);
    for (err, status) in cases {
        assert_eq!(failed_status(&err), status, "{err}");
    }
}

#[test]
fn a_failed_attach_runs_once_the_cause_is_gone() {
    let Some((window, blocker)) = blocked() else {
        return;
    };
    let engine = failing(&window);
    drop(blocker);
    assert!(runs(&engine, window.hwnd()), "never tried again");
}

#[test]
fn a_cause_that_stays_reads_fallback_and_holds_nobody_up() {
    let Some((window, _blocker)) = blocked() else {
        return;
    };
    let engine = failing(&window);
    let other = TestWindow::hidden();
    other.show();
    engine.attach(other.hwnd(), GlassOptions::default());
    let since = Instant::now();
    while since.elapsed() < PAST_A_RETRY {
        assert_eq!(engine.status(window.hwnd()), Some(WindowStatus::Fallback));
        thread::sleep(Duration::from_millis(5));
    }
    assert!(runs(&engine, other.hwnd()));
    assert_eq!(engine.metrics().active_windows, 2);
}

#[test]
fn a_detached_window_is_not_tried_again() {
    let Some((window, blocker)) = blocked() else {
        return;
    };
    let engine = failing(&window);
    engine.detach(window.hwnd());
    assert!(wait_until(PATIENT, || engine
        .status(window.hwnd())
        .is_none()));
    drop(blocker);
    thread::sleep(PAST_A_RETRY);
    assert_eq!(engine.status(window.hwnd()), None);
    assert_eq!(engine.metrics().active_windows, 0);
    renderer_with(window.hwnd(), GlassOptions::default(), &[None; MAX_LENSES])
        .expect("the window is free");
}

#[test]
fn a_destroyed_window_is_let_go() {
    let Some((window, _blocker)) = blocked() else {
        return;
    };
    let hwnd = window.hwnd();
    let engine = failing(&window);
    assert!(wait_until(PATIENT, || engine.metrics().active_windows == 1));
    drop(window);
    assert!(wait_until(PATIENT, || engine.metrics().active_windows == 0));
    assert_eq!(engine.status(hwnd), Some(WindowStatus::Fallback));
}

#[test]
fn a_hidden_failing_window_pauses_and_is_tried_when_shown() {
    use windows::Win32::UI::WindowsAndMessaging::{SW_HIDE, ShowWindow};
    let Some((window, blocker)) = blocked() else {
        return;
    };
    let hwnd = window.hwnd();
    let engine = failing(&window);
    // SAFETY: Our own live window, on its own thread.
    let _ = unsafe { ShowWindow(windows::Win32::Foundation::HWND(hwnd.0 as _), SW_HIDE) };
    let paused = || matches!(engine.status(hwnd), Some(WindowStatus::Paused(_)));
    assert!(wait_until(PATIENT, paused));
    drop(blocker);
    thread::sleep(Duration::from_millis(500));
    assert!(paused(), "tried while hidden");
    window.show();
    assert!(runs(&engine, hwnd));
}

#[test]
fn what_was_asked_while_failing_is_there_once_it_runs() {
    let _switch = lock(&SWITCH);
    STARVED.store(0, SeqCst);
    let Some((window, blocker)) = blocked() else {
        return;
    };
    let hwnd = window.hwnd();
    let engine = failing(&window);
    let mut want: Lenses = [None; MAX_LENSES];
    for (slot, lens) in want.iter_mut().enumerate() {
        *lens = Some(LensSpec::capsule(slot as f32 * 6.0, 3.0, 30.0, 20.0));
        engine.set_lens(hwnd, slot, *lens);
    }
    engine.set_preset(GlassPreset::Frosted);
    *lock(&PROBED) = None;
    *lock(&PROBE) = Some((hwnd.0, want));
    drop(blocker);
    assert!(wait_until(PATIENT, || lock(&PROBED).is_some()), "no frame");
    assert_eq!(*lock(&PROBED), Some(true));
    // The probe runs before the loop publishes its snapshot.
    assert!(runs(&engine, hwnd));
}

/// The rebuild takes options and lenses from the entry, so the entry must keep them.
#[test]
fn a_failing_entry_keeps_the_record_and_takes_a_new_attach() {
    let Some((window, blocker)) = blocked() else {
        return;
    };
    let hwnd = window.hwnd();
    let mut windows = HashMap::new();
    let mut global_look = None;
    let mut transition = LookTransition::new(LookParams::default());
    let mut vibrancy = 0.0;
    let shared = Arc::default();
    let mut send = |cmd, windows: &mut HashMap<Hwnd, ManagedWindow>| {
        assert!(handle(
            cmd,
            windows,
            &mut global_look,
            &mut transition,
            &mut vibrancy,
            &shared,
        ));
    };
    let attach = || EngineCmd::Attach {
        hwnd,
        options: GlassOptions::default(),
    };

    send(attach(), &mut windows);
    let kept = &windows[&hwnd];
    assert!(kept.renderer.is_none());
    assert_eq!(kept.status, WindowStatus::Fallback);
    assert_eq!(kept.recovery.attempts(), 1);
    assert!(kept.next_recovery_at.is_some());

    let frosted = LookParams::from_preset(GlassPreset::Frosted);
    let options = GlassOptions {
        look: frosted,
        ..Default::default()
    };
    let lens = Some(LensSpec::capsule(1.0, 2.0, 30.0, 20.0));
    send(EngineCmd::SetWindowOptions { hwnd, options }, &mut windows);
    let (slot, spec) = (0, lens);
    send(EngineCmd::SetLensSnapped { hwnd, slot, spec }, &mut windows);
    assert_eq!(windows[&hwnd].options.look, frosted);
    assert_eq!(windows[&hwnd].lenses[0], lens);
    let clear = LookParams::from_preset(GlassPreset::Liquid);
    send(EngineCmd::SetGlobalLook(clear), &mut windows);
    assert_eq!(windows[&hwnd].options.look, clear);

    drop(blocker);
    send(attach(), &mut windows);
    assert!(windows[&hwnd].renderer.is_some());
    assert_eq!(windows[&hwnd].status, WindowStatus::Running);
}

/// Handles that name no window leave no entry, whatever was recorded for them before.
#[test]
fn a_window_that_is_gone_leaves_no_entry() {
    use windows::Win32::UI::WindowsAndMessaging::IsWindow;
    // Many plain numbers do name a window (the high word 0x7FFF matches any), so ask Windows.
    let free = |n: &isize| {
        // SAFETY: `IsWindow` accepts any value.
        !unsafe { IsWindow(Some(windows::Win32::Foundation::HWND(*n as _))) }.as_bool()
    };
    let mut gone: Vec<Hwnd> = (0..4000_isize)
        .map(|n| 0x7FFF_0100 + n * 7)
        .filter(free)
        .take(40)
        .chain([isize::MAX, isize::MIN].into_iter().filter(free))
        .filter_map(Hwnd::new)
        .collect();
    let destroyed = TestWindow::hidden();
    gone.push(destroyed.hwnd());
    drop(destroyed);
    assert!(gone.len() > 40, "{}", gone.len());

    let mut windows = HashMap::new();
    let mut global_look = None;
    let mut transition = LookTransition::new(LookParams::default());
    let mut vibrancy = 0.0;
    let shared = Arc::default();
    for hwnd in gone {
        let options = GlassOptions::default();
        assert!(handle(
            EngineCmd::Attach { hwnd, options },
            &mut windows,
            &mut global_look,
            &mut transition,
            &mut vibrancy,
            &shared,
        ));
        assert!(windows.is_empty(), "{hwnd:?}");
        publish_snapshot(&shared, &windows, GlassMetrics::default());
        let status = shared.read().expect("lock").statuses.get(&hwnd).copied();
        assert_eq!(status, Some(WindowStatus::Fallback), "{hwnd:?}");
    }
}

/// The deferred path: the first attempt is a rebuild by the loop, not the attach.
#[test]
fn a_window_attached_while_hidden_reads_fallback_and_then_runs() {
    let window = TestWindow::hidden();
    let hwnd = window.hwnd();
    // The window is held before it is shown. Without capture every attempt fails anyway.
    let blocker = renderer_with(hwnd, GlassOptions::default(), &[None; MAX_LENSES]).ok();
    let engine = GlassEngine::default();
    engine.attach(hwnd, GlassOptions::default());
    assert!(wait_until(PATIENT, || engine.status(hwnd).is_some()));
    assert!(matches!(engine.status(hwnd), Some(WindowStatus::Paused(_))));
    window.show();
    let mut seen = Vec::new();
    assert!(wait_until(PATIENT, || {
        seen.extend(engine.status(hwnd));
        seen.last() == Some(&WindowStatus::Fallback)
    }));
    assert!(!seen.contains(&WindowStatus::Recovering), "{seen:?}");
    if blocker.is_some() {
        drop(blocker);
        assert!(runs(&engine, hwnd));
    }
}

/// One loop with several failing windows, each ending its own way.
#[test]
fn failing_windows_end_each_their_own_way() {
    let Some(mut owned) = (0..6).map(|_| blocked()).collect::<Option<Vec<_>>>() else {
        return;
    };
    let engine = GlassEngine::default();
    for (window, _) in &owned {
        engine.attach(window.hwnd(), GlassOptions::default());
    }
    let ids: Vec<Hwnd> = owned.iter().map(|(window, _)| window.hwnd()).collect();
    assert!(wait_until(PATIENT, || engine.metrics().active_windows == 6));

    engine.detach(ids[0]);
    engine.detach(ids[1]);
    drop(owned.drain(..4));
    // 0 and 1 are detached and destroyed, 2 and 3 destroyed while failing.
    assert!(wait_until(PATIENT, || engine.metrics().active_windows == 2));
    // 4 runs once it is free, 5 stays blocked.
    let (freed, blocker) = owned.remove(0);
    drop(blocker);
    assert!(runs(&engine, freed.hwnd()));
    assert_eq!(engine.status(ids[5]), Some(WindowStatus::Fallback));
    for gone in &ids[..2] {
        assert_eq!(engine.status(*gone), None);
    }
    for gone in &ids[2..4] {
        assert_eq!(engine.status(*gone), Some(WindowStatus::Fallback));
    }
}

/// A fixed stream of commands over a held, a hidden and a destroyed window, against a model.
#[test]
fn any_order_of_commands_keeps_failing_entries_right() {
    let held = TestWindow::hidden();
    let _blocker = renderer_with(held.hwnd(), GlassOptions::default(), &[None; MAX_LENSES]).ok();
    held.show();
    let hidden = TestWindow::hidden();
    let destroyed = TestWindow::hidden();
    let targets = [held.hwnd(), hidden.hwnd(), destroyed.hwnd()];
    drop(destroyed);

    let mut windows: HashMap<Hwnd, ManagedWindow> = HashMap::new();
    let mut global_look = None;
    let mut transition = LookTransition::new(LookParams::default());
    let mut vibrancy = 0.0;
    let shared = Arc::default();
    let mut model: HashMap<Hwnd, Lenses> = HashMap::new();
    let (mut state, mut held_attaches) = (0x2545_F491_4F6C_DD1D_u64, 0);
    for step in 0..600 {
        // xorshift
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        let which = (state % 3) as usize;
        let hwnd = targets[which];
        let slot = (state >> 8) as usize % MAX_LENSES;
        let spec =
            (state & 0x100_0000 == 0).then(|| LensSpec::capsule(step as f32, 3.0, 30.0, 20.0));
        let before = Instant::now();
        let mut attached = false;
        let cmd = match (state >> 16) % 8 {
            0 => {
                attached = true;
                if which != 2 {
                    model.insert(hwnd, [None; MAX_LENSES]);
                }
                let options = GlassOptions::default();
                EngineCmd::Attach { hwnd, options }
            }
            1 => {
                model.remove(&hwnd);
                EngineCmd::Detach(hwnd)
            }
            2 => EngineCmd::SetGlobalLook(LookParams::default()),
            3 => EngineCmd::SetVibrancy(0.5),
            4 => EngineCmd::SetCursor {
                hwnd,
                cursor_px: Some([1.0, 2.0]),
            },
            _ => {
                if let Some(lenses) = model.get_mut(&hwnd) {
                    lenses[slot] = spec;
                }
                EngineCmd::SetLens { hwnd, slot, spec }
            }
        };
        assert!(handle(
            cmd,
            &mut windows,
            &mut global_look,
            &mut transition,
            &mut vibrancy,
            &shared,
        ));
        assert_eq!(windows.len(), model.len(), "step {step}");
        for (id, lenses) in &model {
            let win = &windows[id];
            assert!(win.renderer.is_none(), "step {step}");
            assert_eq!(win.lenses, *lenses, "step {step}");
        }
        if attached && which == 0 {
            held_attaches += 1;
            let win = &windows[&hwnd];
            assert_eq!(win.status, WindowStatus::Fallback, "step {step}");
            assert_eq!(win.recovery.attempts(), 1, "step {step}");
            // The first delay is 100 ms from the failure: never at once, never later.
            let retry_at = win.next_recovery_at.expect("a retry");
            assert!(
                retry_at >= before + Duration::from_millis(100),
                "step {step}"
            );
            assert!(
                retry_at <= Instant::now() + Duration::from_millis(100),
                "step {step}"
            );
        }
    }
    assert!(held_attaches > 10, "{held_attaches}");
}

type Refusal = (fn() -> CaptureError, Vec<Instant>);

/// Windows whose renderers are refused with a chosen error, and when each was asked for.
static REFUSED: std::sync::Mutex<Vec<(isize, Refusal)>> = std::sync::Mutex::new(Vec::new());

/// Called by `new_renderer` in test builds.
pub(super) fn refuse(hwnd: Hwnd) -> Option<CaptureError> {
    let mut refused = lock(&REFUSED);
    let (_, (err, asked)) = refused.iter_mut().find(|(id, _)| *id == hwnd.0)?;
    asked.push(Instant::now());
    Some(err())
}

fn asked(hwnd: Hwnd) -> Vec<Instant> {
    lock(&REFUSED)
        .iter()
        .find(|(id, _)| *id == hwnd.0)
        .map_or_else(Vec::new, |(_, (_, asked))| asked.clone())
}

fn code(code: u32) -> CaptureError {
    let code = HRESULT(code as i32);
    CaptureError::win("test", windows_core::Error::from_hresult(code))
}

#[test]
fn every_error_is_tried_again_and_never_early() {
    use WindowStatus::{Fallback, Recovering};
    let errors: [(fn() -> CaptureError, WindowStatus); 5] = [
        (|| CaptureError::EmptyRegion, Fallback),
        (|| CaptureError::Unsupported("test"), Fallback),
        (|| code(0x8000_4005), Fallback), // E_FAIL
        (|| CaptureError::Timeout, Recovering),
        (|| code(0x887A_0026), Recovering), // DXGI_ERROR_ACCESS_LOST
    ];
    let engine = GlassEngine::default();
    let windows = errors.map(|(err, status)| {
        let window = TestWindow::hidden();
        window.show();
        lock(&REFUSED).push((window.hwnd().0, (err, Vec::new())));
        engine.attach(window.hwnd(), GlassOptions::default());
        (window, status)
    });

    // Seven attempts show every delay up to the 3 s cap.
    assert!(wait_until(PATIENT, || {
        windows.iter().all(|(window, status)| {
            let seen = engine.status(window.hwnd());
            assert!(seen.is_none_or(|seen| seen == *status), "{seen:?}");
            asked(window.hwnd()).len() >= 7
        })
    }));
    for (window, status) in &windows {
        assert_eq!(engine.status(window.hwnd()), Some(*status));
        // Lower bounds only: a loaded machine may be later, never earlier.
        for (pair, delay) in asked(window.hwnd())
            .windows(2)
            .zip([100, 200, 400, 800, 1600, 3000])
        {
            let gap = pair[1] - pair[0];
            assert!(gap >= Duration::from_millis(delay), "{status:?}: {gap:?}");
        }
    }

    lock(&REFUSED).retain(|(id, _)| windows.iter().all(|(w, _)| w.hwnd().0 != *id));
    let capture = TestWindow::hidden();
    capture.show();
    let (hwnd, options) = (capture.hwnd(), GlassOptions::default());
    if renderer_with(hwnd, options, &[None; MAX_LENSES]).is_ok() {
        for (window, _) in &windows {
            assert!(runs(&engine, window.hwnd()));
        }
    }
}
