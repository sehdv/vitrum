//! Attack tests for `GlassEngine::set_effects` through the public API, on a live worker.

use std::time::{Duration, Instant};

use vitrum::{GlassEffects, GlassEngine, GlassOptions, Hwnd, PowerPolicy, WindowStatus};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, SW_SHOWNOACTIVATE, ShowWindow, WS_EX_NOACTIVATE,
    WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_POPUP,
};
use windows_core::w;

struct TestWindow(HWND);

impl TestWindow {
    fn hidden() -> Self {
        // SAFETY: The system `STATIC` class needs no registration; no handle is passed in.
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP,
                w!("STATIC"),
                w!("vitrum-selfcheck-effects-engine"),
                WS_POPUP,
                160,
                160,
                120,
                80,
                None,
                None,
                None,
                None,
            )
        };
        Self(hwnd.expect("create test HWND"))
    }

    fn show(&self) {
        // SAFETY: Owned window, shown without activating.
        let _ = unsafe { ShowWindow(self.0, SW_SHOWNOACTIVATE) };
    }

    fn hwnd(&self) -> Hwnd {
        Hwnd::new(self.0.0 as isize).expect("non-null HWND")
    }
}

impl Drop for TestWindow {
    fn drop(&mut self) {
        // SAFETY: Owned test window handle.
        let _ = unsafe { DestroyWindow(self.0) };
    }
}

/// Waits until the worker has published a status that `done` accepts. A dead
/// worker never does.
fn wait_for(
    engine: &GlassEngine,
    hwnd: Hwnd,
    what: &str,
    done: impl Fn(Option<WindowStatus>) -> bool,
) {
    let deadline = Instant::now() + Duration::from_secs(60);
    while !done(engine.status(hwnd)) {
        assert!(
            Instant::now() < deadline,
            "{what}: status stayed {:?}",
            engine.status(hwnd)
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn hostile_values() -> Vec<GlassEffects> {
    let numbers = [
        0.0,
        -0.0,
        0.5,
        1.0,
        4.0,
        1200.0,
        -1.0,
        f32::MIN_POSITIVE,
        f32::MAX,
        f32::MIN,
        f32::INFINITY,
        f32::NEG_INFINITY,
        f32::NAN,
    ];
    let mut values = vec![
        GlassEffects::default(),
        GlassEffects::PEARL,
        GlassEffects::POOL,
        GlassEffects::FILM_GRAIN,
    ];
    for v in numbers {
        for grain_motion in [false, true] {
            values.push(GlassEffects {
                film: v,
                film_nm: v,
                film_variation: v,
                caustics: v,
                caustic_scale_px: v,
                grain_motion,
                speed: v,
            });
        }
    }
    assert_eq!(values.len(), 4 + 13 * 2);
    values
}

#[test]
fn unknown_and_detached_windows_are_never_created_by_set_effects() {
    let engine = GlassEngine::start(PowerPolicy::default());
    let destroyed = TestWindow::hidden().hwnd();
    let never_attached = TestWindow::hidden();
    let detached = TestWindow::hidden();
    engine.attach(detached.hwnd(), GlassOptions::default());
    engine.detach(detached.hwnd());
    let unknown = [
        Hwnd::new(0x7FFF_0021).expect("non-zero"),
        Hwnd::new(-1).expect("non-zero"),
        destroyed,
        never_attached.hwnd(),
        detached.hwnd(),
    ];
    for hwnd in unknown {
        for effects in hostile_values() {
            engine.set_effects(hwnd, effects);
        }
    }

    // Commands run in order, so this window's status proves all of the above ran.
    let witness = TestWindow::hidden();
    engine.attach(witness.hwnd(), GlassOptions::default());
    wait_for(&engine, witness.hwnd(), "witness", |s| s.is_some());
    for hwnd in unknown {
        assert_eq!(engine.status(hwnd), None, "{hwnd:?}");
    }
    assert_eq!(engine.metrics().active_windows, 1);
}

#[test]
fn hostile_values_keep_the_worker_alive_while_hidden_shown_and_reattached() {
    let engine = GlassEngine::start(PowerPolicy::default());
    let (win, bystander) = (TestWindow::hidden(), TestWindow::hidden());
    let (hwnd, other) = (win.hwnd(), bystander.hwnd());
    engine.attach(hwnd, GlassOptions::default());
    engine.attach(other, GlassOptions::default());
    wait_for(&engine, hwnd, "attach", |s| s.is_some());
    wait_for(&engine, other, "attach bystander", |s| s.is_some());
    let hidden = engine.status(hwnd);
    assert!(
        matches!(hidden, Some(WindowStatus::Paused(_))),
        "{hidden:?}"
    );

    for effects in hostile_values() {
        engine.set_effects(hwnd, effects);
        assert_eq!(engine.status(hwnd), hidden, "{effects:?}");
    }

    // Showing it builds the renderer in the worker, from the last value above.
    win.show();
    wait_for(&engine, hwnd, "show", |s| s.is_some() && s != hidden);
    for effects in hostile_values() {
        engine.set_effects(hwnd, effects);
    }
    // A sample: each re-attach builds a whole renderer, a few hundred ms.
    for effects in hostile_values().into_iter().step_by(5) {
        engine.set_effects(hwnd, effects);
        engine.attach(hwnd, GlassOptions::default());
    }

    engine.detach(hwnd);
    wait_for(&engine, hwnd, "detach", |s| s.is_none());
    assert_eq!(engine.status(other), hidden, "bystander");
}
