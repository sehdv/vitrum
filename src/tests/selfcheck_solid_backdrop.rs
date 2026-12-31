//! Checks that a solid pane shows its own colour and nothing of the screen.

use super::*;
use crate::d3d::D3dContext;
use crate::look::ToneMode;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE, D3D11_SUBRESOURCE_DATA,
    D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT, ID3D11Texture2D,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOSIZE, SetWindowPos,
    ShowWindow, WINDOW_EX_STYLE, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_POPUP,
};
use windows_core::{Interface, w};

const SIZE: u32 = 96;
const UV: [f32; 4] = [0.0, 0.0, 1.0, 1.0];

fn checker(x: u32, y: u32) -> [u8; 4] {
    let v = if (x / 7 + y / 5) % 2 == 0 { 255 } else { 0 };
    [v, v, v, 255]
}

fn stripes(x: u32, _: u32) -> [u8; 4] {
    if x % 30 < 15 {
        [255, 0, 255, 255]
    } else {
        [0, 200, 40, 255]
    }
}

fn texture(ctx: &D3dContext, bind: i32, pixels: Option<&[u8]>) -> ID3D11Texture2D {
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
        BindFlags: bind as u32,
        CPUAccessFlags: 0,
        MiscFlags: 0,
    };
    let data = pixels.map(|p| D3D11_SUBRESOURCE_DATA {
        pSysMem: p.as_ptr().cast(),
        SysMemPitch: SIZE * 4,
        SysMemSlicePitch: 0,
    });
    let mut out = None;
    // SAFETY: `data`, when given, points at SIZE rows of SIZE BGRA8 pixels.
    unsafe {
        ctx.device
            .CreateTexture2D(&desc, data.as_ref().map(std::ptr::from_ref), Some(&mut out))
    }
    .expect("texture");
    out.expect("texture")
}

fn source(ctx: &D3dContext, paint: fn(u32, u32) -> [u8; 4]) -> ID3D11ShaderResourceView {
    let pixels: Vec<u8> = (0..SIZE * SIZE)
        .flat_map(|i| paint(i % SIZE, i / SIZE))
        .collect();
    let tex = texture(ctx, D3D11_BIND_SHADER_RESOURCE.0, Some(&pixels));
    SrvCache::new(1)
        .get_or_create(&ctx.device, &tex)
        .expect("source view")
}

fn read(ctx: &D3dContext, tex: &ID3D11Texture2D, side: u32) -> Vec<u8> {
    let region = crate::types::TextureRegion {
        x: 0,
        y: 0,
        width: side,
        height: side,
    };
    ctx.readback_region_bgra(tex, region).expect("readback")
}

struct Rig {
    ctx: D3dContext,
    glass: GlassPipeline,
    blur: BlurPyramid,
    target: ID3D11Texture2D,
    /// Where the pane sits in the screen picture.
    uv: [f32; 4],
    shape: GlassShape,
    /// Lenses, dispersion, rim sheen: everything that samples the backdrop again.
    effects: bool,
}

impl Rig {
    fn new() -> Self {
        let ctx = D3dContext::new().expect("D3D11 device");
        Self {
            glass: GlassPipeline::new(&ctx.device).expect("pipeline"),
            blur: BlurPyramid::new(&ctx.device).expect("blur"),
            target: texture(&ctx, D3D11_BIND_RENDER_TARGET.0, None),
            ctx,
            uv: UV,
            shape: GlassShape::default(),
            effects: true,
        }
    }

    fn views(
        &mut self,
        solid: &mut SolidBackdrop,
        source: &ID3D11ShaderResourceView,
        passes: usize,
    ) -> (ID3D11ShaderResourceView, ID3D11ShaderResourceView) {
        backdrop_views(
            solid,
            &mut self.blur,
            &self.ctx.device,
            &self.ctx.context,
            source,
            (SIZE, SIZE),
            self.uv,
            (SIZE, SIZE),
            passes,
            2.0,
        )
        .expect("views")
    }

    fn draw(
        &mut self,
        (sharp, blurred): (ID3D11ShaderResourceView, ID3D11ShaderResourceView),
        look: LookParams,
        luma: f32,
    ) -> Vec<u8> {
        let mut lenses = LensBank::new();
        lenses.set_snapped(0, Some(LensSpec::capsule(8.0, 20.0, 50.0, 28.0)));
        lenses.set_snapped(
            1,
            Some(LensSpec::capsule(40.0, 50.0, 40.0, 40.0).with_tint(1.0, 0.2, 0.1, 0.4)),
        );
        let (gpu_lenses, mut count) = lenses.pack_gpu();
        let mut resolved = look.resolve(luma);
        resolved.dispersion = 1.0;
        let mut cursor = Some([30.0, 10.0]);
        if !self.effects {
            count = 0;
            cursor = None;
            resolved.grain = 0.0;
        }
        let constants = GlassConstants::build(
            (SIZE, SIZE),
            self.uv,
            self.shape.resolve(SIZE, SIZE),
            DropShadow::default(),
            resolved,
            gpu_lenses,
            count,
            cursor,
            0.35,
            1.0,
        )
        .with_surface(look.surface.to_gpu());
        let mut rtv = None;
        // SAFETY: `target` has the render-target bind flag.
        unsafe {
            self.ctx
                .device
                .CreateRenderTargetView(&self.target, None, Some(&mut rtv))
        }
        .expect("rtv");
        self.glass
            .draw(
                &self.ctx.context,
                &rtv.expect("rtv"),
                &sharp,
                &blurred,
                (SIZE, SIZE),
                &constants,
            )
            .expect("draw");
        read(&self.ctx, &self.target, SIZE)
    }
}

fn solid(rgb: [f32; 3]) -> SolidBackdrop {
    let mut solid = SolidBackdrop::default();
    solid.set(Some(rgb));
    solid
}

#[test]
fn a_solid_pane_is_the_same_over_any_screen_at_any_screen_brightness() {
    let mut rig = Rig::new();
    let pictures = [source(&rig.ctx, checker), source(&rig.ctx, stripes)];
    let mut flat = solid([0.2, 0.5, 0.8]);
    let mut live = SolidBackdrop::default();
    for preset in GlassPreset::ALL {
        for tone in [ToneMode::Dark, ToneMode::Light, ToneMode::Auto] {
            let mut look = LookParams::from_preset(preset);
            look.tone = tone;
            let passes = look.resolve(0.5).blur_passes;

            let mut seen = Vec::new();
            for (picture, screen) in pictures.iter().zip([0.0, 1.0]) {
                let views = rig.views(&mut flat, picture, passes);
                seen.push(rig.draw(views, look, flat.luma(screen)));
            }
            assert!(seen[0] == seen[1], "{preset:?} {tone:?}: screen shows");

            let mut through = Vec::new();
            for picture in &pictures {
                let views = rig.views(&mut live, picture, passes);
                through.push(rig.draw(views, look, 0.5));
            }
            assert!(through[0] != through[1], "{preset:?} {tone:?}: control");
        }
    }
}

#[test]
fn a_solid_pane_takes_its_tone_from_its_own_colour() {
    let near = |a: f32, b: f32| (a - b).abs() < 0.005;
    for (rgb, own) in [
        ([0.0; 3], 0.0),
        ([1.0; 3], 1.0),
        ([1.0, 0.0, 0.0], 0.2126),
        ([0.0, 1.0, 0.0], 0.7152),
        ([0.0, 0.0, 1.0], 0.0722),
    ] {
        for screen in [0.0, 0.5, 1.0] {
            assert!(near(solid(rgb).luma(screen), own), "{rgb:?} {screen}");
            assert!(near(SolidBackdrop::default().luma(screen), screen));
        }
    }
}

#[test]
fn hostile_colours_are_stored_clamped() {
    let ctx = D3dContext::new().expect("D3D11 device");
    let cases: [(f32, u8); 12] = [
        (0.0, 0),
        (-0.0, 0),
        (1.0, 255),
        (0.5, 128),
        (-3.0, 0),
        (7.0, 255),
        (f32::MAX, 255),
        (f32::MIN, 0),
        (f32::MIN_POSITIVE / 2.0, 0),
        (f32::NAN, 0),
        (f32::INFINITY, 0),
        (f32::NEG_INFINITY, 0),
    ];
    for (value, byte) in cases {
        for channel in 0..3 {
            let mut rgb = [0.2; 3];
            rgb[channel] = value;
            let view = solid(rgb)
                .view(&ctx.device)
                .expect("create")
                .expect("solid");
            // SAFETY: `view` is a live view of a 2D texture.
            let tex: ID3D11Texture2D = unsafe { view.GetResource() }
                .expect("resource")
                .cast()
                .expect("2D texture");
            let mut desc = D3D11_TEXTURE2D_DESC::default();
            // SAFETY: `tex` is live and `desc` is a valid out param.
            unsafe { tex.GetDesc(&mut desc) };
            assert_eq!((desc.Width, desc.Height), (1, 1));
            assert_eq!(desc.Format, DXGI_FORMAT_B8G8R8A8_UNORM);
            let mut want = [51, 51, 51, 255];
            want[2 - channel] = byte;
            assert_eq!(read(&ctx, &tex, 1), want, "{value} in channel {channel}");
        }
    }
}

#[test]
fn the_texture_is_made_once_per_colour() {
    let ctx = D3dContext::new().expect("D3D11 device");
    let mut backdrop = SolidBackdrop::default();
    let view = |b: &mut SolidBackdrop| b.view(&ctx.device).expect("create");
    assert!(!backdrop.set(None), "None is the default");
    assert!(view(&mut backdrop).is_none());

    assert!(backdrop.set(Some([0.0, 1.0, 0.5])));
    let first = view(&mut backdrop).expect("solid");
    for same in [[0.0, 1.0, 0.5], [-1.0, 2.0, 0.5], [f32::NAN, 1.0, 0.5]] {
        assert!(!backdrop.set(Some(same)), "{same:?}");
        assert_eq!(view(&mut backdrop).as_ref(), Some(&first));
    }

    assert!(backdrop.set(Some([1.0, 1.0, 0.5])));
    assert_ne!(view(&mut backdrop).expect("solid"), first);
    assert!(backdrop.set(None));
    assert!(!backdrop.set(None));
    assert!(view(&mut backdrop).is_none());
}

#[test]
fn without_a_solid_colour_the_views_are_the_screen_and_its_blur() {
    let mut rig = Rig::new();
    let picture = source(&rig.ctx, stripes);
    let mut live = SolidBackdrop::default();

    let (sharp, blurred) = rig.views(&mut live, &picture, 0);
    assert_eq!((&sharp, &blurred), (&picture, &picture));

    for passes in 1..=5 {
        let look = LookParams::default();
        let views = rig.views(&mut live, &picture, passes);
        assert_eq!(views.0, picture);
        let got = rig.draw(views, look, 0.5);
        let blurred = BlurPyramid::new(&rig.ctx.device)
            .expect("blur")
            .run(
                &rig.ctx.device,
                &rig.ctx.context,
                &picture,
                (SIZE, SIZE),
                UV,
                (SIZE, SIZE),
                passes,
                2.0,
            )
            .expect("run")
            .0
            .clone();
        let want = rig.draw((picture.clone(), blurred), look, 0.5);
        assert!(got == want, "{passes} passes");

        assert!(rig.blur.smallest_mip().is_some());
        rig.views(&mut solid([0.1; 3]), &picture, passes);
        assert!(rig.blur.smallest_mip().is_none(), "stale mip left behind");
    }
}

#[test]
fn only_a_new_frame_stops_counting_while_solid() {
    for bits in 0..32u8 {
        let [frame, is_solid, bounds, dirty, animating] =
            std::array::from_fn(|i| bits & (1 << i) != 0);
        let want = bounds || dirty || animating || (frame && !is_solid);
        assert_eq!(
            needs_redraw(frame, is_solid, bounds, dirty, animating),
            want,
            "{bits:05b}"
        );
    }
}

struct TestWindow(HWND);

impl TestWindow {
    fn new(style: WINDOW_EX_STYLE) -> Self {
        // SAFETY: The system `STATIC` class needs no registration; no handle is passed in.
        let hwnd = unsafe {
            CreateWindowExW(
                style | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                w!("STATIC"),
                w!("vitrum-selfcheck-solid-backdrop"),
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
        }
        .expect("create test HWND");
        // SAFETY: Owned window, shown without activating.
        let _ = unsafe { ShowWindow(hwnd, SW_SHOWNOACTIVATE) };
        Self(hwnd)
    }

    fn move_to(&self, x: i32, y: i32) {
        // SAFETY: Owned window, moved without resizing or activating.
        unsafe { SetWindowPos(self.0, None, x, y, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE) }
            .expect("move test window");
    }
}

impl Drop for TestWindow {
    fn drop(&mut self) {
        // SAFETY: Owned test window handle.
        let _ = unsafe { DestroyWindow(self.0) };
    }
}

#[test]
fn a_solid_renderer_redraws_only_for_its_own_changes() {
    let window = TestWindow::new(WS_EX_NOREDIRECTIONBITMAP);
    let hwnd = Hwnd::new(window.0.0 as isize).expect("non-null HWND");
    let wait = Some(Duration::from_secs(2));
    let attached = GlassRenderer::attach(hwnd, CaptureConfig::default(), GlassOptions::default());
    let mut renderer = match attached {
        Ok(renderer) => renderer,
        Err(err) => return println!("SKIP: no live capture: {err}"),
    };
    renderer.set_solid_backdrop(Some([0.0, 0.0, 0.0]));
    match renderer.render_frame(wait) {
        Ok(drawn) => assert!(drawn, "first frame"),
        Err(err) => return println!("SKIP: no live capture: {err}"),
    }
    // A second window that jumps about over the pane, so that the screen really
    // changes there and sends a frame before each call.
    let mover = TestWindow::new(WS_EX_TOPMOST);
    let mut jumps = 0;
    let mut new_frame = |renderer: &mut GlassRenderer| {
        jumps += 1;
        mover.move_to(165 + 30 * (jumps % 2), 165);
        renderer.last_frame = None;
        let drawn = renderer.render_frame(wait).expect("render");
        assert!(renderer.last_frame.is_some(), "no frame arrived");
        drawn
    };
    let mut idle = |renderer: &mut GlassRenderer, why: &str| {
        for _ in 0..5 {
            assert!(!new_frame(renderer), "{why}");
        }
    };
    idle(&mut renderer, "idle");
    for luma in [0.0, 1.0, 0.3] {
        renderer.set_backdrop_luma(luma);
        idle(&mut renderer, "screen brightness");
    }
    for luma in [f32::NAN, f32::INFINITY, -7.0] {
        renderer.set_backdrop_luma(luma);
        idle(&mut renderer, "hostile brightness");
    }
    renderer.set_solid_backdrop(Some([-1.0, f32::NAN, 0.0]));
    idle(&mut renderer, "same colour");
    assert!(
        renderer.blur.smallest_mip().is_none(),
        "no blur while solid"
    );
    assert!(renderer.sample_tiny_backdrop_bgra().is_some(), "brightness");

    for next in [Some([1.0, 1.0, 1.0]), None] {
        renderer.set_solid_backdrop(next);
        assert!(renderer.render_frame(wait).expect("render"), "{next:?}");
        if next.is_some() {
            idle(&mut renderer, "drawn once");
        }
    }
    // What the renderer itself drew: the screen's brightness picks no tone.
    let mut look = LookParams {
        tone: ToneMode::Auto,
        ..LookParams::default()
    };
    look.grain = 0.0;
    renderer.set_look(look);
    renderer.set_solid_backdrop(Some([0.0, 0.0, 0.0]));
    let drawn_at = |renderer: &mut GlassRenderer, luma: f32| {
        renderer.set_backdrop_luma(luma);
        // Fills every buffer of the swap chain with the same picture.
        for _ in 0..4 {
            renderer.dirty = true;
            assert!(renderer.render_frame(wait).expect("render"));
        }
        let rtv = renderer.dcomp.backbuffer_rtv().expect("rtv").clone();
        // SAFETY: `rtv` is a live view of the swap chain's 2D back buffer.
        let buffer: ID3D11Texture2D = unsafe { rtv.GetResource() }
            .expect("resource")
            .cast()
            .expect("2D texture");
        let (width, height) = renderer.dcomp.size();
        let region = crate::types::TextureRegion {
            x: 0,
            y: 0,
            width,
            height,
        };
        renderer
            .capture
            .readback_texture_region(&buffer, region)
            .expect("readback")
    };
    let on_dark = drawn_at(&mut renderer, 0.0);
    let on_light = drawn_at(&mut renderer, 1.0);
    let middle = on_dark.len() / 2 + 60 * 4;
    assert!(on_dark[middle] < 60, "black pane: {}", on_dark[middle]);
    assert!(on_dark == on_light, "the screen's brightness shows");
    renderer.set_solid_backdrop(None);
    assert!(renderer.render_frame(wait).expect("render"));
    renderer.set_backdrop_luma(0.0);
    assert!(
        renderer.dirty,
        "without a solid colour the brightness counts"
    );
    assert!(renderer.render_frame(wait).expect("render"));

    // Control: without a solid colour the same screen changes do redraw.
    assert!(
        (0..20).any(|_| new_frame(&mut renderer)),
        "a new frame must count again"
    );
}

#[test]
fn every_colour_is_stored_as_the_clamped_bytes() {
    let values: [(f32, u8); 9] = [
        (0.0, 0),
        (1.0, 255),
        (0.5, 128),
        (-3.0, 0),
        (7.0, 255),
        (f32::MAX, 255),
        (f32::NAN, 0),
        (f32::INFINITY, 0),
        (f32::NEG_INFINITY, 0),
    ];
    let mut cases = 0;
    for (r, rb) in values {
        for (g, gb) in values {
            for (b, bb) in values {
                let mut backdrop = solid([r, g, b]);
                assert_eq!(backdrop.bgra(), Some([bb, gb, rb, 255]), "{r} {g} {b}");
                assert!(!backdrop.set(Some([r, g, b])), "twice: {r} {g} {b}");
                cases += 1;
            }
        }
    }
    assert_eq!(cases, 729);
    for byte in 0..=255u8 {
        let v = f32::from(byte) / 255.0;
        assert_eq!(solid([v; 3]).bgra(), Some([byte, byte, byte, 255]));
    }
}

#[test]
fn a_solid_pane_ignores_the_screen_wherever_and_however_it_sits() {
    let mut rig = Rig::new();
    let pictures = [source(&rig.ctx, checker), source(&rig.ctx, stripes)];
    let uvs = [
        UV,
        [0.31, 0.57, 0.2, 0.1],
        [-0.4, -0.4, 0.5, 0.5],
        [0.9, 0.9, 0.6, 0.6],
    ];
    let shapes = [
        GlassShape::default(),
        GlassShape::Capsule {
            x: 4.0,
            y: 20.0,
            width: 88.0,
            height: 50.0,
        },
    ];
    let mut cases = 0;
    for rgb in [[0.0; 3], [1.0; 3], [0.9, 0.1, 0.4], [f32::NAN, 2.0, -1.0]] {
        let mut flat = solid(rgb);
        for shape in shapes {
            rig.shape = shape;
            let mut first: Option<Vec<u8>> = None;
            for uv in uvs {
                rig.uv = uv;
                for picture in &pictures {
                    for passes in [0, 3, 5] {
                        let mut look = LookParams::from_preset(GlassPreset::Crystal);
                        look.tone = ToneMode::Auto;
                        let views = rig.views(&mut flat, picture, passes);
                        let luma = flat.luma(uv[0]);
                        let got = rig.draw(views, look, luma);
                        // The window position may move nothing either.
                        let want = first.get_or_insert_with(|| got.clone());
                        assert!(got == *want, "{rgb:?} {shape:?} {uv:?} {passes}");
                        cases += 1;
                    }
                }
            }
        }
    }
    assert_eq!(cases, 4 * 2 * 4 * 2 * 3);
}

#[test]
fn the_middle_of_a_solid_pane_is_one_colour() {
    let mut rig = Rig::new();
    rig.effects = false;
    let picture = source(&rig.ctx, checker);
    let levels = [0.0, 0.13, 0.5, 0.77, 1.0];
    let mut cases = 0;
    for r in levels {
        for g in levels {
            for b in levels {
                let mut flat = solid([r, g, b]);
                let views = rig.views(&mut flat, &picture, 3);
                let mut look = LookParams::from_preset(GlassPreset::Liquid);
                look.tint = 1.0;
                let got = rig.draw(views, look, flat.luma(0.5));
                let at = |x: u32, y: u32| {
                    let i = ((y * SIZE + x) * 4) as usize;
                    [got[i], got[i + 1], got[i + 2], got[i + 3]]
                };
                let middle = at(SIZE / 2, SIZE / 2);
                for y in 40..56 {
                    for x in 40..56 {
                        assert_eq!(at(x, y), middle, "{r} {g} {b} at {x},{y}");
                    }
                }
                cases += 1;
            }
        }
    }
    assert_eq!(cases, 125);
}
