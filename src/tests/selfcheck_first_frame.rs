//! Attacks on the wait for a first frame (child module of `engine`, so it sees the loop's switch).

use std::sync::atomic::Ordering::SeqCst;
use std::sync::{Mutex, MutexGuard, Once, PoisonError};

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, SW_HIDE, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOSIZE,
    SWP_NOZORDER, SetWindowPos, ShowWindow, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP, WS_VISIBLE,
};
use windows_core::w;

use super::tests::{ASKS, REBUILDS, STARVED, SWITCH};
use super::*;

/// Every warning logged by this test binary.
static WARNINGS: Mutex<Vec<String>> = Mutex::new(Vec::new());

struct Recorder;

impl log::Log for Recorder {
    fn enabled(&self, meta: &log::Metadata<'_>) -> bool {
        meta.level() <= log::Level::Warn
    }
    fn log(&self, record: &log::Record<'_>) {
        if self.enabled(record.metadata()) {
            lock(&WARNINGS).push(record.args().to_string());
        }
    }
    fn flush(&self) {}
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Takes the switch and starts recording warnings.
fn setup() -> MutexGuard<'static, ()> {
    static LOGGER: Once = Once::new();
    LOGGER.call_once(|| {
        log::set_logger(&Recorder).expect("no other logger in the library tests");
        log::set_max_level(log::LevelFilter::Warn);
    });
    let guard = lock(&SWITCH);
    STARVED.store(0, SeqCst);
    lock(&WARNINGS).clear();
    guard
}

fn warnings_about(hwnd: Hwnd) -> Vec<String> {
    let name = format!("for {hwnd:?}");
    lock(&WARNINGS)
        .iter()
        .filter(|w| w.contains(&name))
        .cloned()
        .collect()
}

struct Window(HWND);

impl Drop for Window {
    fn drop(&mut self) {
        // SAFETY: Owned test window; destroying it twice only fails.
        let _ = unsafe { DestroyWindow(self.0) };
    }
}

impl Window {
    /// A small topmost window inside a 1024 x 768 screen.
    fn open(x: i32, y: i32) -> (Self, Hwnd) {
        // SAFETY: A system window class needs no registration; valid parameters.
        let win = unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST,
                w!("STATIC"),
                w!("vitrum-selfcheck-first-frame"),
                WS_POPUP | WS_VISIBLE,
                x,
                y,
                100,
                70,
                None,
                None,
                None,
                None,
            )
        }
        .expect("create test HWND");
        (Self(win), Hwnd::new(win.0 as isize).expect("non-null HWND"))
    }

    fn show(&self, visible: bool) {
        let how = if visible { SW_SHOWNOACTIVATE } else { SW_HIDE };
        // SAFETY: Our own live window, on its own thread.
        let _ = unsafe { ShowWindow(self.0, how) };
    }
}

fn wait_for(what: &str, limit: Duration, mut done: impl FnMut() -> bool) {
    let start = Instant::now();
    while !done() {
        assert!(start.elapsed() < limit, "timed out waiting for {what}");
        thread::sleep(Duration::from_millis(5));
    }
}

/// Checks `holds` again and again for `span`.
fn throughout(what: &str, span: Duration, mut holds: impl FnMut() -> bool) {
    let start = Instant::now();
    while start.elapsed() < span {
        assert!(holds(), "{what}, after {:?}", start.elapsed());
        thread::sleep(Duration::from_millis(5));
    }
}

fn starve(hwnd: Hwnd) {
    ASKS.store(0, SeqCst);
    REBUILDS.store(0, SeqCst);
    STARVED.store(hwnd.0, SeqCst);
}

fn starved_engine(hwnd: Hwnd) -> GlassEngine {
    starve(hwnd);
    let engine = GlassEngine::default();
    engine.attach(hwnd, GlassOptions::default());
    wait_for("the first ask", Duration::from_secs(20), || {
        ASKS.load(SeqCst) > 0
    });
    engine
}

fn secs(s: u64) -> Duration {
    Duration::from_secs(s)
}

#[test]
fn every_error_and_every_wait_follows_one_rule() {
    let mut errors = vec![CaptureError::Timeout, CaptureError::EmptyRegion];
    for text in ["", "timed out waiting for a captured frame", "Timeout", "é"] {
        errors.push(CaptureError::Unsupported(text));
    }
    // S_OK, WAIT_TIMEOUT, E_PENDING, device removed, device hung.
    for code in [0u32, 0x8007_0102, 0x8000_000A, 0x887A_0005, 0x887A_0006] {
        let source = windows_core::Error::from_hresult(windows_core::HRESULT(code as i32));
        errors.push(CaptureError::win("next_frame", source));
    }
    let mut waits: Vec<Duration> = (0..=6000).map(Duration::from_millis).collect();
    waits.extend([
        Duration::from_nanos(2_999_999_999),
        Duration::from_secs(u64::MAX),
        Duration::MAX,
    ]);

    let mut cases = 0;
    for waited in &waits {
        for err in &errors {
            let want = matches!(err, CaptureError::Timeout) && waited.as_nanos() < 3_000_000_000;
            assert_eq!(keep_waiting(err, *waited), want, "{err} after {waited:?}");
            cases += 1;
        }
    }
    assert_eq!(cases, 6004 * 11);
}

#[test]
fn commands_do_not_disturb_the_wait_and_each_rebuild_warns_once() {
    let _switch = setup();
    let (win, hwnd) = Window::open(560, 420);
    let engine = starved_engine(hwnd);
    let asked = Instant::now();

    let mut round = 0u8;
    throughout(
        "commands disturbed a waiting window",
        Duration::from_millis(2500),
        || {
            round = round.wrapping_add(1);
            let strength = [f32::NAN, -1.0, 0.0, 0.5, 2.0][usize::from(round % 5)];
            engine.set_vibrancy(strength);
            engine.set_window_options(hwnd, GlassOptions::default());
            engine.set_look(LookParams::from_preset(GlassPreset::Frosted));
            engine.transition_preset(GlassPreset::Liquid);
            engine.set_lens(
                hwnd,
                usize::from(round),
                Some(LensSpec::capsule(5.0, 5.0, 40.0, 20.0)),
            );
            engine.set_lens_snapped(hwnd, 0, None);
            engine.set_cursor(hwnd, Some([f32::from(round), -1.0]));
            // SAFETY: Moving our own live window.
            let _ = unsafe {
                SetWindowPos(
                    win.0,
                    None,
                    560 + i32::from(round % 40),
                    420,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                )
            };
            REBUILDS.load(SeqCst) == 0
                && engine.status(hwnd) == Some(WindowStatus::Running)
                && engine.metrics().frames_rendered == 0
        },
    );
    assert!(
        warnings_about(hwnd).is_empty(),
        "{:?}",
        warnings_about(hwnd)
    );

    wait_for("the first rebuild", secs(8), || REBUILDS.load(SeqCst) == 1);
    let first = asked.elapsed();
    assert!(
        first >= Duration::from_millis(2900),
        "rebuilt after {first:?}"
    );
    assert_eq!(warnings_about(hwnd).len(), 1, "{:?}", warnings_about(hwnd));

    // The new renderer gets the full limit again, and so does the one after it.
    let rebuilt = Instant::now();
    wait_for("the second rebuild", secs(8), || REBUILDS.load(SeqCst) == 2);
    let second = rebuilt.elapsed();
    assert!(
        second >= Duration::from_millis(2900),
        "rebuilt again after {second:?}"
    );
    assert_eq!(warnings_about(hwnd).len(), 2, "{:?}", warnings_about(hwnd));
    STARVED.store(0, SeqCst);
}

#[test]
fn a_new_attach_restarts_the_wait_and_detach_or_destroy_end_it() {
    let _switch = setup();
    let (win, hwnd) = Window::open(680, 420);
    let engine = starved_engine(hwnd);

    throughout("rebuilt early", secs(2), || REBUILDS.load(SeqCst) == 0);
    engine.attach(hwnd, GlassOptions::default());
    throughout("the old renderer's wait was kept", secs(2), || {
        REBUILDS.load(SeqCst) == 0 && engine.status(hwnd) == Some(WindowStatus::Running)
    });

    engine.detach(hwnd);
    wait_for("detach", secs(2), || engine.status(hwnd).is_none());
    let asks = ASKS.load(SeqCst);
    throughout(
        "asked a detached window",
        Duration::from_millis(300),
        || ASKS.load(SeqCst) == asks,
    );

    engine.attach(hwnd, GlassOptions::default());
    wait_for("asks after the new attach", secs(20), || {
        ASKS.load(SeqCst) > asks
    });
    // SAFETY: Our own live window, on its own thread.
    unsafe { DestroyWindow(win.0) }.expect("destroy");
    wait_for("the destroyed window to go", secs(2), || {
        engine.status(hwnd).is_none()
    });
    assert_eq!(REBUILDS.load(SeqCst), 0);
    assert!(
        warnings_about(hwnd).is_empty(),
        "{:?}",
        warnings_about(hwnd)
    );
    STARVED.store(0, SeqCst);
}

#[test]
fn a_window_hidden_and_shown_while_waiting_never_says_paused_and_still_draws() {
    let _switch = setup();
    let (win, hwnd) = Window::open(800, 420);
    let engine = starved_engine(hwnd);

    for round in 0..5 {
        win.show(false);
        wait_for("Paused", secs(20), || {
            matches!(engine.status(hwnd), Some(WindowStatus::Paused(_)))
        });
        let asks = ASKS.load(SeqCst);
        throughout("asked a hidden window", Duration::from_millis(100), || {
            ASKS.load(SeqCst) == asks
        });
        win.show(true);
        wait_for("Recovering", secs(20), || {
            engine.status(hwnd) == Some(WindowStatus::Recovering)
        });
        throughout("left Recovering with no frame", secs(1), || {
            engine.status(hwnd) == Some(WindowStatus::Recovering)
        });
        assert_eq!(REBUILDS.load(SeqCst), 0, "round {round}");
    }

    STARVED.store(0, SeqCst);
    wait_for("a drawn frame", secs(20), || {
        engine.status(hwnd) == Some(WindowStatus::Running) && engine.metrics().frames_rendered > 0
    });
    assert_eq!(REBUILDS.load(SeqCst), 0);
    assert!(
        warnings_about(hwnd).is_empty(),
        "{:?}",
        warnings_about(hwnd)
    );
}

#[test]
fn a_waiting_window_does_not_hold_up_the_others_or_the_stop() {
    let _switch = setup();
    let (_waiting, waiting) = Window::open(560, 540);
    let (_drawing, drawing) = Window::open(680, 540);
    let engine = starved_engine(waiting);
    engine.attach(drawing, GlassOptions::default());
    wait_for("the other window to draw", secs(20), || {
        engine.metrics().frames_rendered > 0
    });

    let before = engine.metrics().frames_rendered;
    engine.set_lens(drawing, 0, Some(LensSpec::capsule(5.0, 5.0, 40.0, 20.0)));
    wait_for("the lens to be drawn", secs(20), || {
        engine.metrics().frames_rendered >= before + 5
    });
    let asks = ASKS.load(SeqCst);
    let second = Instant::now();
    throughout("the other window failed", secs(1), || {
        engine.status(drawing) == Some(WindowStatus::Running)
    });
    let turns = ASKS.load(SeqCst) - asks;
    let span = second.elapsed();
    // Only spinning is a fault here; a loaded machine may manage very few turns.
    assert!(
        turns >= 1 && f64::from(turns) <= 260.0 * span.as_secs_f64(),
        "{turns} turns in {span:?}"
    );

    let stopping = Instant::now();
    drop(engine);
    let took = stopping.elapsed();
    // 2 s: far under the 3 s a stop that waited out the limit would take, with room for
    // renderer teardown on a slow CI machine.
    assert!(took < secs(2), "stopped in {took:?}");
    STARVED.store(0, SeqCst);
}

/// The real case from CI: nothing is switched, and a new capture has no frame on the first ask.
#[test]
fn windows_attached_at_once_are_all_drawn() {
    let _switch = setup();
    let windows: Vec<_> = (0..6).map(|i| Window::open(40 + 120 * i, 640)).collect();
    let engine = GlassEngine::default();
    for &(_, hwnd) in &windows {
        engine.attach(hwnd, GlassOptions::default());
    }
    wait_for("all six to be drawn", secs(60), || {
        windows
            .iter()
            .all(|&(_, hwnd)| engine.status(hwnd) == Some(WindowStatus::Running))
            && engine.metrics().frames_rendered >= 6
    });
}
