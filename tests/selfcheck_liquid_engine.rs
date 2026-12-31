//! Attack tests for `GlassEngine::set_liquid` through the public API, on a live worker.

use std::time::{Duration, Instant};

use vitrum::{FrostFade, GlassEngine, GlassOptions, Hwnd, LiquidParams, PowerPolicy, WindowStatus};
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
                w!("vitrum-selfcheck-liquid-engine"),
                WS_POPUP,
                140,
                140,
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

fn hostile_values() -> Vec<LiquidParams> {
    let numbers = [
        0.0,
        -0.0,
        0.5,
        1.0,
        2.0,
        64.0,
        65.0,
        -1.0,
        f32::MIN_POSITIVE,
        f32::MAX,
        f32::MIN,
        f32::INFINITY,
        f32::NEG_INFINITY,
        f32::NAN,
    ];
    let mut values = vec![LiquidParams::default()];
    for v in numbers {
        for merge_slots in [0, 1, u16::MAX] {
            values.push(LiquidParams {
                merge_px: v,
                merge_slots,
                lens_corner_power: v,
                corner_radii: Some([v, 0.0, v, 24.0]),
                frost_fade: Some(FrostFade {
                    start: [v, 0.0],
                    end: [v, v],
                }),
                presence: v,
            });
        }
    }
    assert_eq!(values.len(), 1 + 14 * 3);
    values
}

#[test]
fn unknown_and_detached_windows_are_never_created_by_set_liquid() {
    let engine = GlassEngine::start(PowerPolicy::default());
    let destroyed = TestWindow::hidden().hwnd();
    let never_attached = TestWindow::hidden();
    let detached = TestWindow::hidden();
    engine.attach(detached.hwnd(), GlassOptions::default());
    engine.detach(detached.hwnd());
    let unknown = [
        Hwnd::new(0x7FFF_0011).expect("non-zero"),
        Hwnd::new(-1).expect("non-zero"),
        destroyed,
        never_attached.hwnd(),
        detached.hwnd(),
    ];
    for hwnd in unknown {
        for liquid in hostile_values() {
            engine.set_liquid(hwnd, liquid);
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

    for liquid in hostile_values() {
        engine.set_liquid(hwnd, liquid);
        assert_eq!(engine.status(hwnd), hidden, "{liquid:?}");
    }

    // Showing it builds the renderer in the worker, from the last value above.
    win.show();
    wait_for(&engine, hwnd, "show", |s| s.is_some() && s != hidden);
    for liquid in hostile_values() {
        engine.set_liquid(hwnd, liquid);
    }
    // A sample: each re-attach builds a whole renderer, a few hundred ms.
    for liquid in hostile_values().into_iter().step_by(7) {
        engine.set_liquid(hwnd, liquid);
        engine.attach(hwnd, GlassOptions::default());
    }

    engine.detach(hwnd);
    wait_for(&engine, hwnd, "detach", |s| s.is_none());
    assert_eq!(engine.status(other), hidden, "bystander");
}
