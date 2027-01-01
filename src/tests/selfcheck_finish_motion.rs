//! Jumping the presence and lens movements of a renderer to their end.

use std::time::Duration;

use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, SW_SHOWNOACTIVATE, ShowWindow, WS_EX_NOACTIVATE,
    WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_POPUP,
};

use super::{GlassOptions, GlassRenderer, LiquidState};
use crate::lens::{LensBank, LensSpec};
use crate::liquid::LiquidParams;
use crate::types::{CaptureConfig, Hwnd};

const DT: f32 = 1.0 / 60.0;

fn presence(value: f32) -> LiquidParams {
    LiquidParams {
        presence: value,
        ..LiquidParams::default()
    }
}

fn shown(state: &LiquidState) -> f32 {
    state.gpu(&LensBank::new()).params[3]
}

#[test]
fn finish_lands_on_the_target_and_reports_only_a_visible_change() {
    for (from, to) in [
        (1.0, 0.0),
        (0.0, 1.0),
        (0.2, 0.7),
        (1.0, 0.999),
        (0.0, 0.001),
    ] {
        // Zero steps: the value has not moved yet.
        for steps in [0, 1, 5, 20, 40, 2000] {
            for dt in [0.001, DT, 0.25] {
                let mut state = LiquidState::new();
                state.set(presence(from), true);
                state.set(presence(to), false);
                for _ in 0..steps {
                    state.step(dt);
                }
                let before = shown(&state);
                let case = format!("{from} -> {to}, {steps} steps of {dt}");
                assert_eq!(state.finish(), before != to, "{case}");
                assert_eq!(shown(&state), to, "{case}");
                assert!(!state.is_animating(), "{case}");
                assert!(!state.step(DT), "{case}");
                assert!(!state.finish(), "{case} twice");

                // A later change springs again.
                assert!(state.set(presence(from), false), "{case}");
                assert!(state.is_animating(), "{case}");
                assert_eq!(shown(&state), to, "{case}");
            }
        }
    }
}

#[test]
fn finish_at_rest_changes_nothing() {
    for value in [0.0, 0.5, 1.0] {
        let mut state = LiquidState::new();
        state.set(presence(value), true);
        assert!(!state.finish());
        assert_eq!(shown(&state), value);
        assert!(!state.is_animating());
    }
}

#[test]
fn a_movement_that_shows_its_end_already_is_stopped_without_a_change() {
    // Overshoot is clamped on screen; a value at the target may still have speed.
    for (target, value, velocity) in [(1.0, 1.2, 3.0), (0.0, -0.2, -3.0), (0.5, 0.5, 2.0)] {
        let mut state = LiquidState::new();
        state.set(presence(target), true);
        state.presence.value = value;
        state.presence.velocity = velocity;
        assert!(state.is_animating());
        assert!(!state.finish(), "{value}");
        assert!(!state.is_animating(), "{value}");
        assert_eq!(shown(&state), target);
    }
}

struct Window(windows::Win32::Foundation::HWND);

impl Window {
    fn new() -> Self {
        // SAFETY: The system `STATIC` class needs no registration; no handle is passed in.
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP,
                windows_core::w!("STATIC"),
                windows_core::w!("vitrum-finish-motion"),
                WS_POPUP,
                100,
                100,
                120,
                80,
                None,
                None,
                None,
                None,
            )
        }
        .expect("create test HWND");
        // SAFETY: Owned window, shown without activating.
        let _ = unsafe { ShowWindow(hwnd, SW_SHOWNOACTIVATE) };
        Self(hwnd)
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        // SAFETY: Owned test window handle.
        let _ = unsafe { DestroyWindow(self.0) };
    }
}

fn draw(renderer: &mut GlassRenderer) -> bool {
    (0..50).any(|_| {
        matches!(
            renderer.render_frame(Some(Duration::from_millis(100))),
            Ok(true)
        )
    })
}

#[test]
fn a_live_renderer_draws_the_end_state_once() {
    let window = Window::new();
    let hwnd = Hwnd::new(window.0.0 as isize).expect("non-null HWND");
    let Ok(mut renderer) =
        GlassRenderer::attach(hwnd, CaptureConfig::default(), GlassOptions::default())
    else {
        eprintln!("SKIP: capture unavailable");
        return;
    };
    if !draw(&mut renderer) {
        eprintln!("SKIP: no frame arrived");
        return;
    }
    let spec = LensSpec::capsule(10.0, 10.0, 40.0, 20.0);
    renderer.set_lens_snapped(0, Some(spec));
    assert!(draw(&mut renderer));

    renderer.finish_motion();
    assert!(!renderer.dirty, "at rest");

    // Presence alone, lenses alone, both.
    let moved = LensSpec::capsule(60.0, 40.0, 40.0, 20.0);
    for (next_presence, next_lens) in [(0.2, None), (0.2, Some(moved)), (0.9, Some(spec))] {
        renderer.set_liquid(presence(next_presence));
        if let Some(lens) = next_lens {
            renderer.set_lens(0, Some(lens));
        }
        assert!(renderer.is_animating());
        renderer.dirty = false;
        renderer.finish_motion();
        assert!(renderer.dirty, "{next_presence}");
        assert!(!renderer.is_animating(), "{next_presence}");
        assert!(draw(&mut renderer));
        assert!(!renderer.dirty);
        renderer.finish_motion();
        assert!(!renderer.dirty, "second finish");
    }
}

/// Deterministic pseudo-random numbers below `n`.
fn roll(seed: &mut u64, n: u64) -> usize {
    *seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
    ((*seed >> 33) % n) as usize
}

#[test]
fn finishing_any_history_ends_where_settling_would() {
    let values = [
        0.0,
        0.001,
        0.5,
        0.999,
        1.0,
        -3.0,
        7.0,
        1e30,
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
    ];
    let steps = [0.0, 1e-6, 0.001, DT, 0.05, 0.25, 5.0, -1.0, f32::NAN];
    let mut seed = 3;
    let (mut changed_runs, mut unchanged_runs) = (0, 0);
    for run in 0..3000 {
        let mut finished = LiquidState::new();
        let mut settled = LiquidState::new();
        for _ in 0..roll(&mut seed, 40) {
            if roll(&mut seed, 3) == 0 {
                let new = LiquidParams {
                    merge_px: values[roll(&mut seed, 11)] * 16.0,
                    presence: values[roll(&mut seed, 11)],
                    ..LiquidParams::default()
                };
                let snap = roll(&mut seed, 4) == 0;
                finished.set(new, snap);
                settled.set(new, snap);
            }
            let dt = steps[roll(&mut seed, 9)];
            finished.step(dt);
            settled.step(dt);
        }
        for _ in 0..5000 {
            settled.step(DT);
        }
        assert!(!settled.is_animating(), "run {run}");

        let before = finished.gpu(&LensBank::new());
        let changed = finished.finish();
        let after = finished.gpu(&LensBank::new());
        assert_eq!(after, settled.gpu(&LensBank::new()), "run {run}");
        assert_eq!(finished.params, settled.params, "run {run}");
        assert_eq!(changed, before != after, "run {run}");
        assert!(!finished.is_animating(), "run {run}");
        changed_runs += u32::from(changed);
        unchanged_runs += u32::from(!changed);
    }
    assert!(
        changed_runs > 100 && unchanged_runs > 100,
        "{changed_runs} {unchanged_runs}"
    );
}

#[test]
fn a_live_renderer_marks_dirty_only_for_what_shows() {
    let window = Window::new();
    let hwnd = Hwnd::new(window.0.0 as isize).expect("non-null HWND");
    let Ok(mut renderer) =
        GlassRenderer::attach(hwnd, CaptureConfig::default(), GlassOptions::default())
    else {
        eprintln!("SKIP: capture unavailable");
        return;
    };
    // Before the first frame: that frame stays due.
    renderer.finish_motion();
    assert!(renderer.dirty);
    if !draw(&mut renderer) {
        eprintln!("SKIP: no frame arrived");
        return;
    }

    // A frame already due is not cancelled by finishing at rest.
    let spec = LensSpec::capsule(10.0, 10.0, 40.0, 20.0);
    renderer.set_lens_snapped(0, Some(spec));
    renderer.finish_motion();
    assert!(renderer.dirty);
    assert!(draw(&mut renderer));

    // Moving, but shown at its end already.
    renderer.liquid.presence.velocity = 2.0;
    assert!(renderer.is_animating());
    renderer.finish_motion();
    assert!(!renderer.dirty);
    assert!(!renderer.is_animating());

    // A lens fading out is gone at once, and that shows.
    renderer.set_lens(0, None);
    renderer.dirty = false;
    renderer.finish_motion();
    assert!(renderer.dirty);
    assert!(!renderer.is_animating());
    assert!(draw(&mut renderer));

    let hostile = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -1e30, 1e30, 0.0];
    let mut cases = 0;
    for slot in [0, 7, 15, 16, usize::MAX] {
        for bad in hostile {
            let odd = LensSpec {
                opacity: bad,
                ..LensSpec::capsule(bad, bad, bad, bad)
            };
            for next in [Some(odd), Some(spec), Some(odd), None] {
                renderer.set_lens(slot, next);
                renderer.finish_motion();
                assert!(!renderer.is_animating(), "slot {slot}, {bad}, {next:?}");
                assert!(draw(&mut renderer), "slot {slot}, {bad}, {next:?}");
                renderer.finish_motion();
                assert!(!renderer.dirty, "slot {slot}, {bad}, {next:?}");
                cases += 1;
            }
        }
    }
    assert_eq!(cases, 5 * 6 * 4);
}
