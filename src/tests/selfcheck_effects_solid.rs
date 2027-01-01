//! A solid pane shows no glass effects, and gets them back with the screen.

use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HMODULE, HWND};
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_WARP, D3D_FEATURE_LEVEL_11_0};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW,
    WS_POPUP,
};
use windows_core::Interface;

use super::{Capture, EffectState, GlassOptions, GlassRenderer};
use crate::BackdropArea;
use crate::effects::{EffectClock, GlassEffects, GpuEffects};
use crate::lens::LensSpec;
use crate::liquid::LiquidParams;
use crate::look::GlassPreset;
use crate::types::{Hwnd, TextureRegion};

const SIZE: (i32, i32) = (200, 120);

/// Every named set, still and moving.
fn named() -> Vec<GlassEffects> {
    GlassEffects::ALL_NAMED
        .into_iter()
        .flat_map(|(_, e)| [e, e.moving(4.0)])
        .collect()
}

#[test]
fn the_state_follows_the_model_through_sets_solid_steps_and_draws() {
    let mut table = named();
    table.extend([GlassEffects::default(), GlassEffects::default().moving(2.0)]);
    let mut state = EffectState::new();
    let (mut clock, mut effects, mut solid) =
        (EffectClock::default(), GlassEffects::default(), false);
    let mut seed = 3_u64;
    let mut roll = |n: usize| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        (seed >> 33) as usize % n
    };
    let (mut hidden_due, mut shown_due) = (0, 0);
    for i in 0..20_000 {
        if roll(20) == 0 {
            effects = table[roll(table.len())];
            state.set(effects);
        }
        if roll(15) == 0 {
            solid = !solid;
            state.solid = solid;
        }
        let dt = [0.0, 0.008, 0.034, 0.1, 0.25][roll(5)];
        let gone = roll(4) == 0;
        let due = clock.step(effects, dt);
        assert_eq!(state.step(dt, gone), due && !gone && !solid, "call {i}");
        hidden_due += u32::from(due && solid);
        shown_due += u32::from(due && !solid);
        if roll(3) == 0 {
            let want = if solid {
                GpuEffects::default()
            } else {
                clock.gpu(effects)
            };
            let differs = state.written != want;
            let pending = state.pending_write();
            assert_eq!(pending, differs.then_some(want), "call {i}");
            state.written = pending.unwrap_or(state.written);
        }
    }
    assert!(hidden_due > 100 && shown_due > 100);
}

struct Window(HWND);

impl Window {
    fn new() -> Self {
        // SAFETY: The system `STATIC` class needs no registration; no handle is passed in.
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP,
                windows_core::w!("STATIC"),
                windows_core::w!("vitrum-effects-solid"),
                WS_POPUP,
                300,
                200,
                SIZE.0,
                SIZE.1,
                None,
                None,
                None,
                None,
            )
        }
        .expect("create test HWND");
        Self(hwnd)
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        // SAFETY: Owned test window handle.
        let _ = unsafe { DestroyWindow(self.0) };
    }
}

/// A renderer on the software rasteriser, over a flat texture of its own.
fn warp(window: &Window) -> GlassRenderer {
    let mut device = None;
    // SAFETY: the out-pointer is a valid local Option slot.
    unsafe {
        D3D11CreateDevice(
            None,
            D3D_DRIVER_TYPE_WARP,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            Some(&[D3D_FEATURE_LEVEL_11_0]),
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            None,
        )
    }
    .expect("WARP device");
    let desc = D3D11_TEXTURE2D_DESC {
        Width: 64,
        Height: 64,
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Usage: D3D11_USAGE_DEFAULT,
        BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
        CPUAccessFlags: 0,
        MiscFlags: 0,
    };
    let texels = [128_u8; 64 * 64 * 4];
    let data = D3D11_SUBRESOURCE_DATA {
        pSysMem: texels.as_ptr().cast(),
        SysMemPitch: 64 * 4,
        SysMemSlicePitch: 0,
    };
    let mut texture = None;
    // SAFETY: `data` holds the 64x64 BGRA8 texels that `desc` describes.
    unsafe {
        device
            .expect("WARP device")
            .CreateTexture2D(&desc, Some(&data), Some(&mut texture))
    }
    .expect("texture");
    GlassRenderer::attach_texture(
        Hwnd(window.0.0 as isize),
        &texture.expect("texture"),
        BackdropArea::Window,
        GlassOptions::default(),
    )
    .expect("attach")
}

/// Lets the next `render_frame` see that 100 ms went by.
fn rewind(r: &mut GlassRenderer) {
    r.last_tick = Instant::now()
        .checked_sub(Duration::from_millis(100))
        .expect("uptime");
}

/// Draws twice, so that buffer 0 holds a whole drawn frame again, and reads it.
fn pixels(renderer: &mut GlassRenderer) -> Vec<u8> {
    for _ in 0..2 {
        rewind(renderer);
        renderer.dirty = true;
        assert!(renderer.render_frame(None).expect("render"));
    }
    let rtv = renderer.dcomp.backbuffer_rtv().expect("rtv").clone();
    // SAFETY: The view is live and views a 2D texture.
    let buffer: ID3D11Texture2D = unsafe { rtv.GetResource() }
        .expect("resource")
        .cast()
        .expect("texture");
    let (width, height) = renderer.dcomp.size();
    let Capture::Still(source) = &renderer.capture else {
        panic!("a still renderer");
    };
    let whole = TextureRegion {
        x: 0,
        y: 0,
        width,
        height,
    };
    source
        .readback_texture_region(&buffer, whole)
        .expect("read")
}

/// The effect values in the buffer the device has bound at pixel slot 1.
fn bound(r: &GlassRenderer) -> GpuEffects {
    let (device, context) = (r.capture.device(), r.capture.context());
    let mut slot = [None];
    let mut staging = None;
    let desc = D3D11_BUFFER_DESC {
        ByteWidth: 32,
        Usage: D3D11_USAGE_STAGING,
        CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
        ..Default::default()
    };
    let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
    // SAFETY: one slot into an array of one; the staging buffer is CPU readable and
    // as large as the effect buffer and `GpuEffects`, 32 bytes of floats.
    unsafe {
        context.PSGetConstantBuffers(1, Some(&mut slot));
        let buffer = slot[0].take().expect("a buffer at slot 1");
        device
            .CreateBuffer(&desc, None, Some(&mut staging))
            .expect("staging");
        let staging = staging.expect("staging");
        context.CopyResource(&staging, &buffer);
        context
            .Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))
            .expect("map");
        let value = mapped.pData.cast::<GpuEffects>().read_unaligned();
        context.Unmap(&staging, 0);
        value
    }
}

#[test]
fn a_solid_pane_draws_as_without_effects_whenever_they_were_set() {
    let window = Window::new();
    let colour = Some([0.2, 0.4, 0.6]);
    let mut renderer = warp(&window);
    renderer.set_solid_backdrop(colour);
    let plain = pixels(&mut renderer);
    for e in named() {
        // Set while solid, then set before the pane turns solid.
        renderer.set_effects(e);
        for when in ["set while solid", "set before"] {
            for step in 0..3 {
                assert!(pixels(&mut renderer) == plain, "{e:?} {when}, step {step}");
                assert_eq!(bound(&renderer), GpuEffects::default(), "{e:?}");
            }
            renderer.set_solid_backdrop(None);
            pixels(&mut renderer);
            renderer.set_solid_backdrop(colour);
        }
    }
}

#[test]
fn the_first_frame_after_solid_has_the_current_effects() {
    let window = Window::new();
    let mut renderer = warp(&window);
    let mut clock = EffectClock::default();
    assert!(renderer.render_frame(None).expect("render"));
    let mut before = GlassEffects::default();
    let mut table = named();
    table.push(GlassEffects::default());
    for e in table {
        renderer.set_effects(before);
        renderer.set_solid_backdrop(Some([f32::NAN, 2.0, 0.5]));
        renderer.set_effects(e);
        // The clock runs on behind the solid colour.
        for _ in 0..3 {
            rewind(&mut renderer);
            renderer.render_frame(None).expect("render");
        }
        assert_eq!(bound(&renderer), GpuEffects::default(), "{e:?}");
        clock = renderer.effects.clock;
        renderer.set_solid_backdrop(None);
        assert!(renderer.dirty, "{e:?}");
        renderer.last_tick = Instant::now();
        assert!(renderer.render_frame(None).expect("render"), "{e:?}");
        assert_eq!(bound(&renderer), clock.gpu(e), "{e:?}");
        before = e;
    }
    assert!(
        clock.gpu(GlassEffects::PEARL).film[3] > 0.0,
        "the clock stood still"
    );
}

#[test]
fn moving_effects_ask_for_no_picture_while_solid() {
    let window = Window::new();
    let mut renderer = warp(&window);
    // Moving grain asks for pictures only on a look that shows it.
    renderer.set_look(crate::LookParams {
        grain: 0.04,
        ..Default::default()
    });
    assert!(renderer.render_frame(None).expect("render"));
    // Without its window `render_frame` fails right after the clocks, so
    // `dirty` shows what they asked for.
    drop(window);
    for e in named() {
        let moves = e.grain_motion || (e.speed > 0.0 && (e.film > 0.0 || e.caustics > 0.0));
        for solid in [None, Some([0.0; 3]), None] {
            renderer.effects = EffectState::new();
            renderer.solid.set(None);
            renderer.set_effects(e);
            renderer.set_solid_backdrop(solid);
            renderer.dirty = false;
            rewind(&mut renderer);
            assert!(renderer.render_frame(None).is_err(), "the window is gone");
            assert_eq!(renderer.dirty, moves && solid.is_none(), "{e:?} {solid:?}");
        }
    }
}

/// Every field at both ends, beyond them and broken, alone and all at once.
fn wild() -> Vec<GlassEffects> {
    let mut all = named();
    for v in [0.0, 1.0, 4.0, 1200.0, -1.0, 1e30, f32::NAN, f32::INFINITY] {
        all.push(GlassEffects {
            film: v,
            film_nm: v,
            film_variation: v,
            caustics: v,
            caustic_scale_px: v,
            grain_motion: true,
            speed: v,
        });
        all.push(GlassEffects {
            caustics: v,
            ..GlassEffects::default()
        });
        all.push(GlassEffects {
            film: v,
            ..GlassEffects::default()
        });
    }
    all
}

#[test]
fn any_order_of_public_calls_leaves_the_right_values_on_the_device() {
    let window = Window::new();
    let mut renderer = warp(&window);
    let table = wild();
    let colours = [
        None,
        Some([0.0; 3]),
        Some([1.0; 3]),
        Some([0.9, 0.1, 0.3]),
        Some([f32::NAN; 3]),
        Some([-3.0, 9.0, f32::INFINITY]),
    ];
    let (mut effects, mut solid) = (GlassEffects::default(), false);
    let mut seed = 11_u64;
    let mut roll = |n: usize| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        (seed >> 33) as usize % n
    };
    let (mut hidden, mut shown) = (0, 0);
    for i in 0..1500 {
        match roll(5) {
            0 => {
                effects = table[roll(table.len())];
                renderer.set_effects(effects);
            }
            1 => {
                let colour = colours[roll(colours.len())].filter(|_| roll(2) == 0);
                solid = colour.is_some();
                renderer.set_solid_backdrop(colour);
            }
            2 => renderer.set_liquid(LiquidParams {
                presence: [0.0, 0.5, 1.0][roll(3)],
                ..LiquidParams::default()
            }),
            3 => renderer.backdrop_changed(),
            _ => {}
        }
        assert_eq!(renderer.effects.solid, solid, "call {i}");
        if roll(2) == 0 {
            rewind(&mut renderer);
            renderer.dirty = true;
            assert!(renderer.render_frame(None).expect("render"), "call {i}");
            let want = if solid {
                hidden += 1;
                GpuEffects::default()
            } else {
                shown += 1;
                renderer.effects.clock.gpu(effects.sanitized())
            };
            assert_eq!(bound(&renderer), want, "call {i}: {effects:?}");
        }
    }
    assert!(hidden > 200 && shown > 100, "{hidden} {shown}");
}

#[test]
fn a_solid_pane_with_lenses_and_every_look_ignores_every_effect() {
    let window = Window::new();
    let mut renderer = warp(&window);
    let lens = LensSpec::capsule(90.0, 60.0, 80.0, 50.0).with_tint(1.0, 0.2, 0.1, 0.4);
    renderer.set_lens_snapped(0, Some(lens));
    let table = wild();
    let mut cases = 0;
    for (n, preset) in GlassPreset::ALL.into_iter().enumerate() {
        renderer.set_preset(preset);
        renderer.set_solid_backdrop(Some([[0.0; 3], [1.0; 3], [0.5, 0.1, 0.8]][n % 3]));
        renderer.set_effects(GlassEffects::default());
        let plain = pixels(&mut renderer);
        for e in table.iter().skip(n % 5).step_by(5) {
            renderer.set_effects(*e);
            assert!(pixels(&mut renderer) == plain, "{preset:?} {e:?}");
            cases += 1;
        }
    }
    assert!(cases >= GlassPreset::ALL.len() * 6, "{cases}");
}

#[test]
fn a_screen_pane_shows_its_effects_before_and_after_a_solid_one() {
    let window = Window::new();
    let mut renderer = warp(&window);
    let bare = pixels(&mut renderer);
    let mut cases = 0;
    for (name, e) in GlassEffects::ALL_NAMED {
        renderer.set_effects(e);
        let before = pixels(&mut renderer);
        // Grain frame 0 is the still grain, so only the other sets change pixels.
        assert_eq!(before != bare, !e.grain_motion, "{name}");
        renderer.set_solid_backdrop(Some([0.3; 3]));
        pixels(&mut renderer);
        renderer.set_solid_backdrop(None);
        assert!(pixels(&mut renderer) == before, "{name}");
        cases += 1;
    }
    assert_eq!(cases, 5);
}

#[test]
fn the_phase_moves_on_behind_the_solid_colour() {
    let window = Window::new();
    let mut renderer = warp(&window);
    renderer.set_effects(GlassEffects::PEARL.moving(1.0));
    renderer.set_solid_backdrop(Some([0.0; 3]));
    let before = renderer.effects.clock.gpu(renderer.effects.effects).film[3];
    for _ in 0..10 {
        rewind(&mut renderer);
        renderer.render_frame(None).expect("render");
    }
    renderer.set_solid_backdrop(None);
    assert!(renderer.render_frame(None).expect("render"));
    // Ten steps of 100 ms, of a loop of 24 s.
    let turned = bound(&renderer).film[3] - before;
    assert!(turned >= std::f32::consts::TAU / 24.0, "{turned}");
}
