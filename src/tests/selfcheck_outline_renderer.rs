//! Giving a renderer its outline.

use std::time::Duration;

use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, SW_SHOWNOACTIVATE, ShowWindow, WS_EX_NOACTIVATE,
    WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_POPUP,
};

use super::{GlassOptions, GlassRenderer};
use crate::glass_shader::{GlassConstants, GlassOutline, GlassPipeline};
use crate::lens::LensBank;
use crate::look::LookParams;
use crate::shape::{DropShadow, GlassShape};
use crate::types::{CaptureConfig, Hwnd, TextureRegion};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_RENDER_TARGET, D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};

struct Window(windows::Win32::Foundation::HWND);

impl Window {
    fn new() -> Self {
        // SAFETY: The system `STATIC` class needs no registration; no handle is passed in.
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP,
                windows_core::w!("STATIC"),
                windows_core::w!("vitrum-outline-renderer"),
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

fn frame(renderer: &mut GlassRenderer) -> bool {
    renderer.render_frame(None).expect("render")
}

#[test]
fn a_live_renderer_redraws_once_for_each_outline_that_differs() {
    let window = Window::new();
    let hwnd = Hwnd::new(window.0.0 as isize).expect("non-null HWND");
    let Ok(mut renderer) =
        GlassRenderer::attach(hwnd, CaptureConfig::default(), GlassOptions::default())
    else {
        eprintln!("SKIP: capture unavailable");
        return;
    };
    // New screen frames do not redraw a solid pane, so only a change does.
    renderer.set_solid_backdrop(Some([0.2, 0.4, 0.6]));
    let drawn = (0..50).any(|_| {
        matches!(
            renderer.render_frame(Some(Duration::from_millis(100))),
            Ok(true)
        )
    });
    if !drawn {
        eprintln!("SKIP: no frame arrived");
        return;
    }

    const NAN: f32 = f32::NAN;
    const INF: f32 = f32::INFINITY;
    // Colour, width, and whether it differs from the row above (first: from none).
    let rows = [
        ([0.0, 0.0, 0.0], 0.0, false),
        ([NAN, -1.0, -0.0], NAN, false),
        ([1.0, 1.0, 0.0], 2.0, true),
        ([1.0, 1.0, 0.0], 2.0, false),
        ([7.0, INF, -INF], 2.0, false),
        ([1.0, 1.0, 0.5], 2.0, true),
        ([1.0, 1.0, 0.5], 3.0, true),
        ([NAN, NAN, NAN], 3.0, true),
        ([NAN, NAN, NAN], 3.0, false),
        ([0.0, 0.0, 0.0], 3.0, false),
        ([0.0, 0.0, 0.0], INF, true),
        ([0.0, 0.0, 0.0], 1e30, false),
        ([0.0, 0.0, 0.0], NAN, true),
        ([0.0, 0.0, 0.0], -5.0, false),
    ];
    for (row, (rgb, width, differs)) in rows.into_iter().enumerate() {
        renderer.set_outline(GlassOutline::new(rgb, width));
        assert_eq!(renderer.dirty, differs, "row {row}");
        assert_eq!(frame(&mut renderer), differs, "row {row}");
        assert!(!frame(&mut renderer), "row {row}: a second frame");
    }

    // Back to none.
    renderer.set_outline(GlassOutline::new([1.0; 3], 1.0));
    assert!(frame(&mut renderer));
    renderer.set_outline(GlassOutline::default());
    assert!(frame(&mut renderer));
    assert!(!frame(&mut renderer));

    // The same value leaves a frame that is already due in place.
    renderer.set_outline(GlassOutline::new([1.0; 3], 1.0));
    renderer.set_outline(GlassOutline::new([1.0; 3], 1.0));
    assert!(renderer.dirty);
    assert!(frame(&mut renderer));
}

const SIZE: u32 = 128;

/// The renderer on its own window; `None` without capture.
fn attach(window: &Window) -> Option<GlassRenderer> {
    let hwnd = Hwnd::new(window.0.0 as isize).expect("non-null HWND");
    let attached =
        GlassRenderer::attach(hwnd, CaptureConfig::default(), GlassOptions::default()).ok();
    if attached.is_none() {
        eprintln!("SKIP: capture unavailable");
    }
    attached
}

fn first_frame(renderer: &mut GlassRenderer) -> bool {
    let drawn = (0..50).any(|_| {
        matches!(
            renderer.render_frame(Some(Duration::from_millis(100))),
            Ok(true)
        )
    });
    if !drawn {
        eprintln!("SKIP: no frame arrived");
    }
    drawn
}

/// What `pipeline` draws over a flat backdrop, on the renderer's device.
fn drawn_by(renderer: &mut GlassRenderer, pipeline: Option<&GlassPipeline>) -> Vec<u8> {
    let device = renderer.capture.device().clone();
    let context = renderer.capture.context().clone();
    renderer.solid.set(Some([0.2, 0.4, 0.6]));
    let backdrop = renderer.solid.view(&device).expect("view").expect("solid");
    let desc = D3D11_TEXTURE2D_DESC {
        Width: SIZE,
        Height: SIZE,
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Usage: D3D11_USAGE_DEFAULT,
        BindFlags: D3D11_BIND_RENDER_TARGET.0 as u32,
        CPUAccessFlags: 0,
        MiscFlags: 0,
    };
    let (mut texture, mut rtv) = (None, None);
    // SAFETY: a plain render target and its view, both out params.
    unsafe {
        device
            .CreateTexture2D(&desc, None, Some(&mut texture))
            .expect("texture");
        device
            .CreateRenderTargetView(texture.as_ref().expect("texture"), None, Some(&mut rtv))
            .expect("rtv");
    }
    let lenses = LensBank::new();
    let (gpu_lenses, count) = lenses.pack_gpu();
    let constants = GlassConstants::build(
        (SIZE, SIZE),
        [0.0, 0.0, 1.0, 1.0],
        GlassShape::default().resolve(SIZE, SIZE),
        DropShadow::default(),
        LookParams::default().resolve(0.5),
        gpu_lenses,
        count,
        None,
        0.0,
        0.0,
    )
    .with_liquid(renderer.liquid.gpu(&lenses));
    pipeline
        .unwrap_or(&renderer.glass)
        .draw(
            &context,
            &rtv.expect("rtv"),
            &backdrop,
            &backdrop,
            (SIZE, SIZE),
            &constants,
        )
        .expect("draw");
    let whole = TextureRegion {
        x: 0,
        y: 0,
        width: SIZE,
        height: SIZE,
    };
    renderer
        .capture
        .readback_texture_region(&texture.expect("texture"), whole)
        .expect("readback")
}

#[test]
fn the_renderers_pipeline_draws_the_outline_it_was_last_given() {
    let window = Window::new();
    let Some(mut renderer) = attach(&window) else {
        return;
    };
    let mut reference = GlassPipeline::new(renderer.capture.device()).expect("pipeline");
    let plain = drawn_by(&mut renderer, Some(&reference));

    // A new renderer has none; then changes before and after the first frame.
    assert!(drawn_by(&mut renderer, None) == plain, "new renderer");
    let mut cases = 0;
    for after_first_frame in [false, true] {
        if after_first_frame && !first_frame(&mut renderer) {
            return;
        }
        for (rgb, width) in [
            ([1.0, 0.0, 0.0], 3.0),
            ([0.0, 1.0, 0.0], 3.0),
            ([0.0, 1.0, 0.0], 9.0),
            ([f32::NAN, 7.0, -3.0], 2.0),
            ([1.0, 1.0, 1.0], f32::INFINITY),
            ([1.0, 1.0, 1.0], f32::NAN),
            ([0.0, 0.0, 1.0], 1.0),
        ] {
            let outline = GlassOutline::new(rgb, width);
            reference.set_outline(outline);
            let want = drawn_by(&mut renderer, Some(&reference));
            // Twice: the repeated value must not undo the first.
            renderer.set_outline(outline);
            renderer.set_outline(outline);
            assert!(drawn_by(&mut renderer, None) == want, "{rgb:?} {width}");
            assert_eq!(want != plain, width > 0.0, "{rgb:?} {width}");
            cases += 1;
        }
        renderer.set_outline(GlassOutline::default());
        assert!(drawn_by(&mut renderer, None) == plain, "back to none");
    }
    assert_eq!(cases, 14);
}

#[test]
fn dirty_follows_the_bounded_value_over_any_sequence() {
    let window = Window::new();
    let Some(mut renderer) = attach(&window) else {
        return;
    };
    let values = [
        0.0,
        -0.0,
        f32::MIN_POSITIVE,
        0.5,
        1.0,
        1.000_001,
        -1.0,
        65536.0,
        65537.0,
        f32::MAX,
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
    ];
    let mut seed = 7_u64;
    let mut roll = || {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        values[((seed >> 33) % values.len() as u64) as usize]
    };
    let (mut present, mut channels) = ([0.0_f32; 4], [0.0_f32; 4]);
    let (mut changed, mut kept) = (0, 0);
    for step in 0..20_000 {
        // One channel at a time, so that equal neighbours are common.
        channels[step % 4] = roll();
        let [r, g, b, width] = channels;
        // `max` drops a NaN, which leaves the documented 0.
        let bounded =
            [(r, 1.0), (g, 1.0), (b, 1.0), (width, 65536.0)].map(|(v, top)| v.max(0.0).min(top));
        renderer.dirty = false;
        renderer.set_outline(GlassOutline::new([r, g, b], width));
        assert_eq!(
            renderer.dirty,
            bounded != present,
            "step {step}: {channels:?}"
        );
        changed += u32::from(renderer.dirty);
        kept += u32::from(!renderer.dirty);
        present = bounded;
    }
    assert!(changed > 1000 && kept > 1000, "{changed} {kept}");
}

#[test]
fn a_change_draws_over_a_live_backdrop_and_stays_due_when_a_frame_fails() {
    let window = Window::new();
    let Some(mut renderer) = attach(&window) else {
        return;
    };
    if !first_frame(&mut renderer) {
        return;
    }
    for width in 1..=20_u8 {
        renderer.set_outline(GlassOutline::new([1.0; 3], f32::from(width)));
        assert!(frame(&mut renderer), "width {width}");
        assert!(!renderer.dirty, "width {width}");
    }

    renderer.set_outline(GlassOutline::default());
    drop(window);
    assert!(renderer.render_frame(None).is_err());
    assert!(renderer.dirty);
}
