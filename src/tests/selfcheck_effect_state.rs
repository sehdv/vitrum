//! The effect state of the renderer, and `GlassRenderer::set_effects` on a window.

use std::time::{Duration, Instant};

use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BUFFER_DESC, D3D11_CPU_ACCESS_READ, D3D11_MAP_READ, D3D11_MAPPED_SUBRESOURCE,
    D3D11_USAGE_STAGING,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, SW_SHOWNOACTIVATE, ShowWindow, WS_EX_NOACTIVATE,
    WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_POPUP,
};

use super::{EffectState, GlassOptions, GlassRenderer, LiquidState};
use crate::effects::{EffectClock, GlassEffects, GpuEffects};
use crate::liquid::LiquidParams;
use crate::types::{CaptureConfig, Hwnd};

fn moving() -> GlassEffects {
    GlassEffects::PEARL.moving(1.0)
}

/// Every named set, still and moving, and some bad values.
fn table() -> Vec<GlassEffects> {
    let mut all = vec![GlassEffects::default()];
    for (_, e) in GlassEffects::ALL_NAMED {
        all.extend([e, e.moving(1.0), e.moving(4.0)]);
    }
    for bad in [f32::NAN, f32::INFINITY, -7.0, 1e30] {
        all.push(GlassEffects {
            film: bad,
            film_nm: bad,
            caustics: bad,
            speed: bad,
            ..moving()
        });
    }
    all
}

/// Writes the pending values as `render_frame` does before a draw.
fn draw(state: &mut EffectState) -> bool {
    let pending = state.pending_write();
    if let Some(value) = pending {
        state.written = value;
    }
    pending.is_some()
}

#[test]
fn only_a_new_value_is_a_change() {
    let mut state = EffectState::new();
    assert!(!state.set(GlassEffects::default()));
    for e in table() {
        let changed = state.effects != e.sanitized();
        assert_eq!(state.set(e), changed, "{e:?}");
        assert!(!state.set(e), "{e:?} twice");
        assert_eq!(state.effects, e.sanitized());
    }
}

#[test]
fn still_effects_are_never_due() {
    let mut still = vec![GlassEffects::default(), GlassEffects::default().moving(4.0)];
    still.extend([
        GlassEffects::PEARL,
        GlassEffects::SOAP_FILM,
        GlassEffects::OIL_SLICK,
        GlassEffects::POOL,
        moving().moving(f32::NAN),
    ]);
    for e in still {
        let mut state = EffectState::new();
        state.set(e);
        for dt in [0.0, 0.008, 0.1, 0.25, 60.0, -1.0, f32::NAN].repeat(20) {
            assert!(!state.step(dt, false), "{e:?} {dt}");
        }
    }
}

#[test]
fn due_pictures_follow_the_clock_and_each_draw_has_the_current_values() {
    let table = table();
    let mut state = EffectState::new();
    let mut clock = EffectClock::default();
    let mut seed = 1_u64;
    let mut roll = |n: usize| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        (seed >> 33) as usize % n
    };
    for i in 0..20_000 {
        if roll(20) == 0 {
            state.set(table[roll(table.len())]);
        }
        let dt = [0.0, 0.008, 0.034, 0.1, 0.25][roll(5)];
        let gone = roll(4) == 0;
        let due = clock.step(state.effects, dt);
        assert_eq!(state.step(dt, gone), due && !gone, "call {i}");
        if roll(3) == 0 {
            let want = clock.gpu(state.effects);
            let differs = state.written != want;
            assert_eq!(draw(&mut state), differs, "call {i}");
            assert_eq!(state.written, want, "call {i}");
        }
    }
}

#[test]
fn a_write_is_offered_only_for_new_gpu_values_and_again_until_it_succeeds() {
    let mut state = EffectState::new();
    // The new buffer already holds the defaults.
    assert_eq!(state.written, GpuEffects::default());
    assert_eq!(state.pending_write(), None);
    state.set(GlassEffects::default().moving(2.0));
    assert_eq!(state.pending_write(), None);
    state.set(GlassEffects::PEARL);
    let first = state.pending_write().expect("new values");
    assert_eq!(state.pending_write(), Some(first), "not yet written");
    assert!(draw(&mut state));
    assert_eq!(state.pending_write(), None);
    // Speed alone is no shader value.
    assert!(state.set(moving()));
    assert_eq!(state.pending_write(), None);
    assert!(state.set(GlassEffects::default()));
    assert_eq!(state.pending_write(), Some(GpuEffects::default()));
}

#[test]
fn a_faded_glass_keeps_time_but_is_not_due() {
    // (presence, snapped, frames of spring before the check, gone)
    for (presence, snap, frames, gone) in [
        (1.0, true, 0, false),
        (0.5, true, 0, false),
        (0.001, true, 0, false),
        (0.0, true, 0, true),
        (-3.0, true, 0, true),
        // Fading out still shows.
        (0.0, false, 1, false),
        (0.0, false, 600, true),
    ] {
        let mut liquid = LiquidState::new();
        liquid.set(
            LiquidParams {
                presence,
                ..LiquidParams::default()
            },
            snap,
        );
        for _ in 0..frames {
            liquid.step(1.0 / 60.0);
        }
        let row = format!("presence {presence}, snap {snap}, frames {frames}");
        assert_eq!(liquid.is_gone(), gone, "{row}");
        let mut state = EffectState::new();
        state.set(moving());
        assert_eq!(state.step(0.1, liquid.is_gone()), !gone, "{row}");
        assert!(draw(&mut state));
        assert!(state.written.film[3] > 0.0, "{row}: the clock stood still");
        // Rising again shows from the current phase and is due at once.
        liquid.set(LiquidParams::default(), false);
        liquid.step(1.0 / 60.0);
        let before = state.written.film[3];
        assert!(state.step(0.1, liquid.is_gone()), "{row}");
        assert!(draw(&mut state));
        assert!(state.written.film[3] > before, "{row}");
    }
}

#[test]
fn every_odd_value_is_a_change_at_most_once_and_never_reaches_the_shader_raw() {
    let odd = [
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
        f32::MIN,
        f32::MAX,
        -0.0,
        0.0,
        1e-45,
        0.5,
        1.0,
        4.0,
        1200.0,
    ];
    let mut state = EffectState::new();
    let mut cases = 0;
    for field in 0..6 {
        for a in odd {
            for b in odd {
                let mut e = moving();
                let at = |e: &mut GlassEffects, i: usize, v: f32| match i {
                    0 => e.film = v,
                    1 => e.film_nm = v,
                    2 => e.film_variation = v,
                    3 => e.caustics = v,
                    4 => e.caustic_scale_px = v,
                    _ => e.speed = v,
                };
                at(&mut e, field, a);
                at(&mut e, (field + 1) % 6, b);
                state.set(e);
                assert!(!state.set(e), "{e:?} twice");
                assert!(!state.set(e.sanitized()), "{e:?} sanitized");
                state.step(0.25, false);
                draw(&mut state);
                assert_eq!(state.pending_write(), None, "{e:?}");
                let v = state.written;
                assert!(
                    v.film.iter().chain(&v.light).all(|x| x.is_finite()),
                    "{e:?}"
                );
                cases += 1;
            }
        }
    }
    assert_eq!(cases, 6 * 12 * 12);
}

#[test]
fn gone_means_a_resting_zero_presence_whatever_led_there() {
    let values = [
        f32::NAN,
        f32::INFINITY,
        -3.0,
        -0.0,
        0.0,
        1e-45,
        f32::MIN_POSITIVE,
        1e-6,
        0.001,
        0.5,
        0.999,
        1.0,
        7.0,
    ];
    let steps = [0.0, 1e-6, 0.008, 1.0 / 60.0, 0.1, 0.25, 5.0, -1.0, f32::NAN];
    let mut seed = 7_u64;
    let mut roll = |n: usize| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        (seed >> 33) as usize % n
    };
    let lenses = crate::lens::LensBank::new();
    let (mut gone_seen, mut shown_seen) = (0, 0);
    for run in 0..500 {
        let mut liquid = LiquidState::new();
        let mut drawn = false;
        for op in 0..200 {
            if roll(10) == 0 {
                let presence = values[roll(values.len())];
                liquid.set(
                    LiquidParams {
                        presence,
                        ..LiquidParams::default()
                    },
                    !drawn,
                );
                drawn = true;
            }
            liquid.step(steps[roll(steps.len())]);
            let zero = !liquid.is_animating() && liquid.gpu(&lenses).params[3] == 0.0;
            assert_eq!(liquid.is_gone(), zero, "run {run} op {op}");
            gone_seen += u32::from(zero);
            shown_seen += u32::from(!zero);
        }
        // Every fade to nothing ends gone.
        liquid.set(
            LiquidParams {
                presence: 0.0,
                ..LiquidParams::default()
            },
            false,
        );
        for _ in 0..600 {
            liquid.step(1.0 / 60.0);
        }
        assert!(liquid.is_gone(), "run {run}");
    }
    assert!(
        gone_seen > 1000 && shown_seen > 1000,
        "{gone_seen} {shown_seen}"
    );
}

/// The eight floats of the buffer bound at pixel slot 1.
fn slot_one(r: &GlassRenderer) -> [f32; 8] {
    let (device, context) = (r.capture.device(), r.capture.context());
    let mut bound = [None];
    let mut staging = None;
    let desc = D3D11_BUFFER_DESC {
        ByteWidth: 32,
        Usage: D3D11_USAGE_STAGING,
        CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
        ..Default::default()
    };
    let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
    let mut values = [0.0f32; 8];
    // SAFETY: one slot into an array of one; the staging buffer is CPU readable and
    // as large as the effect buffer and `values`, 32 bytes.
    unsafe {
        context.PSGetConstantBuffers(1, Some(&mut bound));
        let buffer = bound[0].take().expect("a buffer at slot 1");
        device
            .CreateBuffer(&desc, None, Some(&mut staging))
            .expect("staging");
        let staging = staging.expect("staging");
        context.CopyResource(&staging, &buffer);
        context
            .Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))
            .expect("map");
        std::ptr::copy_nonoverlapping(mapped.pData.cast::<f32>(), values.as_mut_ptr(), 8);
        context.Unmap(&staging, 0);
    }
    values
}

fn floats(e: GpuEffects) -> [f32; 8] {
    let mut all = [0.0; 8];
    all[..4].copy_from_slice(&e.film);
    all[4..].copy_from_slice(&e.light);
    all
}

/// Lets the next `render_frame` see that 100 ms went by.
fn rewind(r: &mut GlassRenderer) {
    r.last_tick = Instant::now()
        .checked_sub(Duration::from_millis(100))
        .expect("uptime");
}

struct Window(HWND);

impl Drop for Window {
    fn drop(&mut self) {
        // SAFETY: Owned test window handle.
        let _ = unsafe { DestroyWindow(self.0) };
    }
}

#[test]
fn set_effects_dirties_a_live_renderer_and_frames_carry_the_phase() {
    // SAFETY: The system `STATIC` class needs no registration; no handle is passed in.
    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP,
            windows_core::w!("STATIC"),
            windows_core::w!("vitrum-effect-state"),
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
    let window = Window(hwnd);
    // SAFETY: Owned window, shown without activating.
    let _ = unsafe { ShowWindow(window.0, SW_SHOWNOACTIVATE) };
    let target = Hwnd::new(window.0.0 as isize).expect("non-null HWND");
    let options = GlassOptions {
        // Moving grain asks for pictures only on a look that shows it.
        look: crate::LookParams {
            grain: 0.04,
            ..Default::default()
        },
        ..Default::default()
    };
    let Ok(mut renderer) = GlassRenderer::attach(target, CaptureConfig::default(), options) else {
        eprintln!("SKIP: capture unavailable");
        return;
    };
    let frame = |r: &mut GlassRenderer| r.render_frame(Some(Duration::from_millis(100)));
    if !(0..50).any(|_| matches!(frame(&mut renderer), Ok(true))) {
        eprintln!("SKIP: no frame drawn");
        return;
    }
    renderer.set_effects(GlassEffects::default());
    assert!(!renderer.dirty, "same value");
    renderer.set_effects(moving());
    assert!(renderer.dirty, "new value");
    assert!(!renderer.is_animating());
    assert!(frame(&mut renderer).expect("frame"));
    assert!(!renderer.dirty);
    renderer.set_effects(moving());
    assert!(!renderer.dirty, "same value");

    let before = renderer.effects.written.film[3];
    rewind(&mut renderer);
    assert!(
        frame(&mut renderer).expect("frame"),
        "a due picture is drawn"
    );
    assert!(renderer.effects.written.film[3] > before);
    assert_eq!(renderer.effects.pending_write(), None);
    assert!(!renderer.is_animating());

    // The device holds what each drawn frame was given.
    let table = table();
    for e in table.iter().chain([&GlassEffects::default()]) {
        renderer.set_effects(*e);
        rewind(&mut renderer);
        renderer.dirty = true;
        assert!(frame(&mut renderer).expect("frame"), "{e:?}");
        let want = floats(renderer.effects.clock.gpu(e.sanitized()));
        assert_eq!(slot_one(&renderer), want, "{e:?}");
    }

    // Without its window `render_frame` fails right after the clocks, so
    // `dirty` shows what they asked for.
    drop(window);
    for (e, presence, due) in [
        (moving(), 1.0, true),
        (moving(), 0.001, true),
        (moving(), 0.0, false),
        (GlassEffects::POOL.moving(4.0), 1.0, true),
        (GlassEffects::FILM_GRAIN, 1.0, true),
        (GlassEffects::FILM_GRAIN, 0.0, false),
        (GlassEffects::PEARL, 1.0, false),
        (GlassEffects::default().moving(4.0), 1.0, false),
    ] {
        renderer.liquid.set(
            LiquidParams {
                presence,
                ..LiquidParams::default()
            },
            true,
        );
        renderer.effects = EffectState::new();
        renderer.effects.set(e);
        renderer.dirty = false;
        rewind(&mut renderer);
        assert!(frame(&mut renderer).is_err(), "the window is gone");
        assert_eq!(renderer.dirty, due, "{e:?} at presence {presence}");
    }
}

impl GlassRenderer {
    /// The effects it holds, also for the engine's tests.
    pub(crate) fn held_effects(&self) -> GlassEffects {
        self.effects.effects
    }
}
