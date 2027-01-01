#![allow(warnings, clippy::all)]
//! Lenses of windows without a renderer, through the public API only.
//!
//! How a lens is seen from outside: setting a slot to what it already shows moves nothing, and
//! anything else starts an animation. The policy below gives an animating window a frame rate
//! of its own, which `metrics().target_fps` reports.

use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use vitrum::components::GlassScene;
use vitrum::{GlassEngine, GlassOptions, Hwnd, LensSpec, MAX_LENSES, PowerPolicy, WindowStatus};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, DispatchMessageW, MSG, PM_REMOVE, PeekMessageW, SW_HIDE,
    SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER, SetWindowPos, ShowWindow,
    WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};
use windows_core::w;

const LIMIT: Duration = Duration::from_secs(60);
const ANIMATING: u32 = 77;
type Lenses = [Option<LensSpec>; MAX_LENSES];

fn one_at_a_time() -> MutexGuard<'static, ()> {
    static TURN: Mutex<()> = Mutex::new(());
    TURN.lock().unwrap_or_else(PoisonError::into_inner)
}

fn engine() -> GlassEngine {
    let engine = GlassEngine::start(PowerPolicy {
        foreground_ac_fps: 60,
        foreground_battery_fps: ANIMATING,
        background_fps: 20,
        animating_battery_fps: ANIMATING,
        ..PowerPolicy::default()
    });
    // These tests watch a lens move, also where Windows has animations off.
    engine.set_follow_system_prefs(false);
    engine
}

struct Window(HWND, i32);

impl Window {
    fn hidden(place: i32) -> Self {
        let x = 40 + 150 * place;
        let window = unsafe {
            CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP,
                w!("STATIC"),
                w!("vitrum-falsifier-pr30"),
                WS_POPUP,
                x,
                320,
                130,
                80,
                None,
                None,
                None,
                None,
            )
        };
        Self(window.expect("create the test window"), x)
    }

    fn id(&self) -> Hwnd {
        Hwnd::new(self.0.0 as isize).expect("non-null window")
    }

    fn show(&self, visible: bool) {
        let how = if visible { SW_SHOWNOACTIVATE } else { SW_HIDE };
        let _ = unsafe { ShowWindow(self.0, how) };
    }

    /// Off every screen a renderer has nothing to draw: it fails, and the engine makes another.
    fn on_screen(&self, on: bool) {
        let x = if on { self.1 } else { -30_000 };
        let flags = SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE;
        unsafe { SetWindowPos(self.0, None, x, 320, 0, 0, flags) }.expect("move the window");
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        let _ = unsafe { DestroyWindow(self.0) };
    }
}

fn wait_for(what: &str, mut done: impl FnMut() -> bool) {
    let start = Instant::now();
    while !done() {
        assert!(start.elapsed() < LIMIT, "{what}: not within {LIMIT:?}");
        let mut msg = MSG::default();
        while unsafe { PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE) }.as_bool() {
            unsafe { DispatchMessageW(&msg) };
        }
        thread::sleep(Duration::from_millis(1));
    }
}

fn animating(engine: &GlassEngine) -> bool {
    engine.metrics().target_fps == ANIMATING
}

/// Waits until every command sent before is done; tells whether anything animated meanwhile.
fn settle(engine: &GlassEngine) -> bool {
    let marker = Window::hidden(0);
    let mut moved = false;
    engine.attach(marker.id(), GlassOptions::default());
    wait_for("the marker comes", || {
        moved |= animating(engine);
        engine.status(marker.id()).is_some()
    });
    engine.detach(marker.id());
    wait_for("the marker goes", || {
        moved |= animating(engine);
        engine.status(marker.id()).is_none()
    });
    moved
}

/// Waits until the window is drawn again and nothing moves.
fn rest(case: &str, engine: &GlassEngine, window: &Window) {
    wait_for(&format!("{case}: at rest"), || {
        let before = engine.metrics().frames_rendered;
        engine.set_cursor(window.id(), Some([before as f32 % 50.0, 1.0]));
        let moved = settle(engine);
        engine.status(window.id()) == Some(WindowStatus::Running)
            && engine.metrics().frames_rendered > before
            && !moved
    });
}

fn assert_shows(case: &str, engine: &GlassEngine, window: &Window, want: &Lenses) {
    rest(case, engine, window);
    for (slot, spec) in want.iter().enumerate() {
        engine.set_lens(window.id(), slot, *spec);
        assert!(!settle(engine), "{case}: slot {slot} did not show {spec:?}");
    }
    // The check itself works: a lens that is not there yet does animate.
    engine.set_lens(window.id(), 5, Some(lens(63.0)));
    wait_for(&format!("{case}: a new lens animates"), || {
        animating(engine)
    });
    engine.set_lens_snapped(window.id(), 5, want[5]);
    rest(case, engine, window);
}

fn lens(x: f32) -> LensSpec {
    LensSpec::capsule(x, 12.0, 30.0, 20.0)
}

fn send(engine: &GlassEngine, id: Hwnd, snapped: bool, slot: usize, spec: Option<LensSpec>) {
    if snapped {
        engine.set_lens_snapped(id, slot, spec);
    } else {
        engine.set_lens(id, slot, spec);
    }
}

/// Shows a window and fails when a lens fades or moves before it is at rest.
fn show_still(case: &str, engine: &GlassEngine, window: &Window) {
    let before = engine.metrics().frames_rendered;
    window.show(true);
    wait_for(&format!("{case}: the first frame"), || {
        assert!(!animating(engine), "{case}: a lens faded in or moved");
        engine.metrics().frames_rendered > before
    });
    assert!(!settle(engine), "{case}: a lens faded in or moved");
}

/// The reported fault: components synced once, before the window has a renderer.
#[test]
fn a_scene_synced_before_the_first_frame_has_its_glass() {
    let _turn = one_at_a_time();
    let engine = engine();
    let window = Window::hidden(1);
    engine.attach(window.id(), GlassOptions::default());
    let mut scene = GlassScene::new();
    let mut want: Lenses = [None; MAX_LENSES];
    for slot in 0..3 {
        want[slot] = Some(lens(30.0 * slot as f32));
        assert_eq!(scene.push_lens(lens(30.0 * slot as f32)), Some(slot));
    }
    assert_eq!(scene.sync_to_engine(&engine, window.id()), 3);
    settle(&engine);
    show_still("scene", &engine, &window);
    assert_eq!(scene.sync_to_engine(&engine, window.id()), 0);
    assert_shows("scene", &engine, &window, &want);
}

/// Two windows, both ways to set a lens, every slot: before the first renderer, on a live one,
/// and while renderers fail. Then a new attach, with and without a detach, has none of them.
#[test]
fn lenses_follow_their_window_through_every_renderer() {
    let _turn = one_at_a_time();
    let mut cases = 0;
    for snapped in [false, true] {
        for detach in [false, true] {
            let case = |step: &str| format!("snapped {snapped}, detach {detach}, {step}");
            let engine = engine();
            let windows = [Window::hidden(1), Window::hidden(2)];
            let mut want: [Lenses; 2] = [[None; MAX_LENSES]; 2];

            // Set, replaced and taken away while there is no renderer; the windows differ.
            for (w, window) in windows.iter().enumerate() {
                engine.attach(window.id(), GlassOptions::default());
                for slot in 0..MAX_LENSES {
                    send(&engine, window.id(), snapped, slot, Some(lens(90.0)));
                    want[w][slot] = match (slot + w) % 3 {
                        0 => None,
                        1 => Some(lens(slot as f32 * 5.0)),
                        _ => Some(lens(slot as f32 * 4.0).with_tint(0.9, 0.1, 0.1, 0.8)),
                    };
                    send(&engine, window.id(), !snapped, slot, want[w][slot]);
                }
                send(&engine, window.id(), snapped, MAX_LENSES, Some(lens(1.0)));
                send(&engine, window.id(), snapped, usize::MAX, Some(lens(1.0)));
            }
            settle(&engine);
            for (w, window) in windows.iter().enumerate() {
                show_still(&case("first renderer"), &engine, window);
                assert_shows(&case("first renderer"), &engine, window, &want[w]);
            }

            // Changed on the live renderer, then again while renderers fail.
            let (id, other) = (windows[0].id(), &windows[1]);
            for slot in (0..MAX_LENSES).step_by(3) {
                want[0][slot] = Some(lens(70.0 - slot as f32));
                send(&engine, id, snapped, slot, want[0][slot]);
            }
            want[0][1] = None;
            send(&engine, id, snapped, 1, None);
            rest(&case("changed live"), &engine, &windows[0]);
            windows[0].on_screen(false);
            wait_for(&case("the renderer fails"), || {
                engine.status(id) == Some(WindowStatus::Recovering)
            });
            for slot in (2..MAX_LENSES).step_by(4) {
                want[0][slot] = (slot % 8 == 2).then(|| lens(55.0));
                send(&engine, id, snapped, slot, want[0][slot]);
            }
            settle(&engine);
            windows[0].on_screen(true);
            assert_shows(&case("rebuilt"), &engine, &windows[0], &want[0]);
            assert_shows(&case("the other window"), &engine, other, &want[1]);

            // A new attach starts without lenses; the other window keeps its own.
            windows[0].show(false);
            if detach {
                engine.detach(id);
                engine.set_lens(id, 4, Some(lens(8.0)));
            }
            engine.attach(id, GlassOptions::default());
            settle(&engine);
            windows[0].show(true);
            assert_shows(
                &case("attached again"),
                &engine,
                &windows[0],
                &[None; MAX_LENSES],
            );
            assert_shows(&case("still the other"), &engine, other, &want[1]);
            cases += 1;
        }
    }
    assert_eq!(cases, 4);
}
