//! Moving grain asks for pictures only while the pane shows grain.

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
use crate::effects::{EffectClock, GlassEffects};
use crate::lens::LensSpec;
use crate::liquid::LiquidParams;
use crate::look::{GlassPreset, LookParams};
use crate::types::{Hwnd, TextureRegion};

struct Window(HWND);

impl Window {
    fn new() -> Self {
        // SAFETY: The system `STATIC` class needs no registration; no handle is passed in.
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP,
                windows_core::w!("STATIC"),
                windows_core::w!("vitrum-grain-due"),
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
        };
        Self(hwnd.expect("create test HWND"))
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

fn grainy(grain: f32) -> LookParams {
    LookParams {
        grain,
        ..LookParams::default()
    }
}

fn presence(renderer: &mut GlassRenderer, presence: f32) {
    let liquid = LiquidParams {
        presence,
        ..LiquidParams::default()
    };
    renderer.liquid.set(liquid, true);
}

/// Whether a frame 100 ms later is asked for. The window must be gone, so that
/// `render_frame` fails right after the clocks and `dirty` keeps their answer.
fn due(renderer: &mut GlassRenderer) -> bool {
    renderer.dirty = false;
    renderer.last_tick = Instant::now()
        .checked_sub(Duration::from_millis(100))
        .expect("uptime");
    assert!(renderer.render_frame(None).is_err(), "the window is gone");
    renderer.dirty
}

#[test]
fn grain_alone_is_due_only_when_the_shader_draws_it() {
    let window = Window::new();
    let mut renderer = warp(&window);
    assert!(renderer.render_frame(None).expect("render"));
    drop(window);

    let mut looks: Vec<LookParams> = GlassPreset::ALL
        .into_iter()
        .map(LookParams::from_preset)
        .collect();
    let edge = [-1.0, f32::NAN, f32::INFINITY, 0.0, 0.0005, 0.001];
    let above = [0.001_f32.next_up(), 0.002, 0.04, 0.25, 9.0];
    looks.extend(edge.into_iter().chain(above).map(grainy));

    let (mut shown, mut hidden) = (0, 0);
    for look in looks {
        for p in [0.0, 0.01, 0.1, 0.6, 1.0] {
            let grain = look.resolve(0.5).grain;
            let seen = grain * p > 0.001;
            renderer.set_look(look);
            presence(&mut renderer, p);
            renderer.effects = EffectState::new();
            renderer.effects.set(GlassEffects::FILM_GRAIN);
            assert_eq!(
                due(&mut renderer),
                seen,
                "grain {} presence {p}",
                look.grain
            );
            shown += u32::from(seen);
            hidden += u32::from(!seen);
        }
    }
    assert!(shown > 20 && hidden > 20, "{shown} {hidden}");
}

#[test]
fn a_look_with_grain_moves_it_at_once_and_film_and_water_never_wait() {
    let window = Window::new();
    let mut renderer = warp(&window);
    assert!(renderer.render_frame(None).expect("render"));
    drop(window);

    renderer.set_effects(GlassEffects::FILM_GRAIN);
    for _ in 0..3 {
        renderer.set_look(grainy(0.0));
        assert!(!due(&mut renderer));
        let kept = renderer.effects.clock.gpu(GlassEffects::FILM_GRAIN);
        assert!(!due(&mut renderer));
        assert_eq!(renderer.effects.clock.gpu(GlassEffects::FILM_GRAIN), kept);
        renderer.set_look(grainy(0.04));
        assert!(due(&mut renderer));
        assert_ne!(renderer.effects.clock.gpu(GlassEffects::FILM_GRAIN), kept);
    }

    for (_, e) in GlassEffects::ALL_NAMED {
        let e = e.moving(4.0);
        let flows = e.speed > 0.0 && (e.film > 0.0 || e.caustics > 0.0);
        for grain in [0.0, 0.04] {
            renderer.set_look(grainy(grain));
            renderer.effects = EffectState::new();
            renderer.effects.set(e);
            let want = flows || (e.grain_motion && grain > 0.0);
            assert_eq!(due(&mut renderer), want, "{e:?} {grain}");
        }
    }
}

/// Against a plain clock that is told of the grain motion only while it is seen.
#[test]
fn grain_coming_and_going_never_disturbs_the_phase() {
    let mut table: Vec<GlassEffects> = GlassEffects::ALL_NAMED
        .into_iter()
        .flat_map(|(_, e)| [e, e.moving(4.0)])
        .collect();
    table.push(GlassEffects {
        grain_motion: true,
        ..GlassEffects::PEARL.moving(1.0)
    });
    let mut state = EffectState::new();
    let mut clock = EffectClock::default();
    let mut effects = GlassEffects::default();
    let mut seed = 7_u64;
    let mut roll = |n: usize| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        (seed >> 33) as usize % n
    };
    for i in 0..20_000 {
        if roll(20) == 0 {
            effects = table[roll(table.len())];
            state.set(effects);
        }
        if roll(7) == 0 {
            state.grainless = !state.grainless;
        }
        let dt = [0.0, 0.008, 0.034, 0.084, 0.25][roll(5)];
        let mut told = effects;
        told.grain_motion &= !state.grainless;
        assert_eq!(state.step(dt, false), clock.step(told, dt), "call {i}");
        assert_eq!(state.clock.gpu(effects), clock.gpu(effects), "call {i}");
    }
}

/// The drawn picture with the grain `steps` frames on.
fn picture(renderer: &mut GlassRenderer, steps: u32) -> Vec<u8> {
    for _ in 0..2 {
        renderer.effects.clock = EffectClock::default();
        for _ in 0..steps {
            renderer
                .effects
                .clock
                .step(GlassEffects::FILM_GRAIN, 1.0 / 12.0);
        }
        renderer.last_tick = Instant::now();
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

/// The shader is the judge: a picture that the grain frame changes must be due, and
/// one the shader draws no grain on must not.
#[test]
fn due_agrees_with_the_pictures_the_shader_draws() {
    let window = Window::new();
    let mut renderer = warp(&window);
    renderer.set_effects(GlassEffects::FILM_GRAIN);

    let mut looks: Vec<LookParams> = GlassPreset::ALL
        .into_iter()
        .map(LookParams::from_preset)
        .collect();
    let values = [
        -1.0,
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
        0.0,
        0.0005,
        0.001,
        0.001_f32.next_up(),
        0.0011,
        0.002,
        0.01,
        0.04,
        0.25,
        9.0,
    ];
    looks.extend(values.map(grainy));
    let lens = LensSpec {
        x: 40.0,
        y: 30.0,
        width: 50.0,
        height: 40.0,
        corner_radius: 12.0,
        opacity: 1.0,
        refraction_boost: 1.25,
        rim_boost: 1.2,
        tint_rgba: [0.2, 0.4, 0.9, 0.3],
    };

    let mut cases = Vec::new();
    for lenses in [false, true] {
        renderer.set_lens_snapped(0, lenses.then_some(lens));
        for (i, look) in looks.iter().enumerate() {
            for p in [0.0, 0.004, 0.025, 0.026, 0.1, 0.6, 1.0] {
                renderer.set_look(*look);
                presence(&mut renderer, p);
                let frames = [0, 1, 2].map(|n| picture(&mut renderer, n));
                let moves = frames[0] != frames[1] || frames[1] != frames[2];
                let shown = look.resolve(0.5).grain * p;
                let case = format!("look {i}, grain {}, presence {p}", look.grain);
                if shown <= 0.001 {
                    assert!(!moves, "{case}: drawn below the limit");
                } else if shown >= 0.01 {
                    assert!(moves, "{case}: no grain drawn");
                }
                cases.push((case, *look, p, shown > 0.001, moves));
            }
        }
    }
    assert_eq!(cases.len(), 2 * (GlassPreset::ALL.len() + values.len()) * 7);

    drop(window);
    for (case, look, p, drawn, moves) in cases {
        renderer.set_look(look);
        presence(&mut renderer, p);
        renderer.effects = EffectState::new();
        renderer.effects.set(GlassEffects::FILM_GRAIN);
        let due = due(&mut renderer);
        assert_eq!(due, drawn, "{case}");
        assert!(due || !moves, "{case}: a changing picture is not asked for");
    }
}

/// The public setters, with presence sprung and not snapped, and a solid pane.
#[test]
fn the_public_setters_and_a_sprung_presence_are_followed() {
    let window = Window::new();
    let mut renderer = warp(&window);
    assert!(renderer.render_frame(None).expect("render"));
    drop(window);
    renderer.set_effects(GlassEffects::FILM_GRAIN);

    let options = |grain| GlassOptions {
        look: grainy(grain),
        ..GlassOptions::default()
    };
    for (grain, target, want) in [
        (0.04, 1.0, true),
        (0.04, 0.02, false),
        (0.04, 0.03, true),
        (0.04, 0.0, false),
        (0.04, 0.5, true),
        (0.002, 0.4, false),
        (0.002, 0.6, true),
        (0.0, 1.0, false),
        (0.25, 7.0, true),
        (0.25, -7.0, false),
    ] {
        renderer.set_options(options(grain));
        renderer.set_liquid(LiquidParams {
            presence: target,
            ..LiquidParams::default()
        });
        for _ in 0..200 {
            due(&mut renderer);
        }
        assert!(!renderer.is_animating(), "{grain} {target}");
        assert_eq!(due(&mut renderer), want, "{grain} {target}");
    }

    renderer.set_liquid(LiquidParams::default());
    for _ in 0..200 {
        due(&mut renderer);
    }
    for preset in GlassPreset::ALL {
        renderer.set_preset(preset);
        let grain = LookParams::from_preset(preset).grain;
        assert_eq!(due(&mut renderer), grain > 0.001, "{preset:?}");
    }

    // One step per frame on return: nothing was saved up while there was no grain.
    renderer.set_look(grainy(0.0));
    for _ in 0..50 {
        assert!(!due(&mut renderer));
    }
    let mut want = renderer.effects.clock;
    assert!(want.step(GlassEffects::FILM_GRAIN, 0.1));
    renderer.set_look(grainy(0.04));
    assert!(due(&mut renderer));
    assert_eq!(
        renderer.effects.clock.gpu(GlassEffects::FILM_GRAIN),
        want.gpu(GlassEffects::FILM_GRAIN)
    );

    renderer.set_solid_backdrop(Some([0.5; 3]));
    assert!(!due(&mut renderer), "solid");
    renderer.set_solid_backdrop(None);
    assert!(due(&mut renderer), "screen again");
}
