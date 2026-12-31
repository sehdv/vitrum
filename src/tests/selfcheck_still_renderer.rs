//! What the glass really draws over a picture, read from the swap chain.

use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_R8G8B8A8_UNORM,
    DXGI_FORMAT_R10G10B10A2_UNORM, DXGI_FORMAT_R16G16B16A16_FLOAT, DXGI_SAMPLE_DESC,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, SWP_NOACTIVATE, SWP_NOZORDER, SetWindowPos, WS_EX_NOACTIVATE,
    WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_POPUP,
};
use windows_core::Interface;

use super::{Capture, GlassOptions, GlassRenderer};
use crate::backdrop::{BackdropArea, BackdropImage, cover_rect};
use crate::d3d::D3dContext;
use crate::look::LookParams;
use crate::quality::QualityTier;
use crate::types::{Hwnd, ScreenRect, TextureRegion};

const SIZE: (i32, i32) = (200, 120);

struct Window(HWND);

impl Window {
    fn new() -> Self {
        // SAFETY: The system `STATIC` class needs no registration; no handle is passed in.
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP,
                windows_core::w!("STATIC"),
                windows_core::w!("vitrum-still-pixels"),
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

    fn hwnd(&self) -> Hwnd {
        Hwnd(self.0.0 as isize)
    }

    fn place(&self, x: i32, y: i32) {
        // SAFETY: Owned window.
        unsafe {
            SetWindowPos(
                self.0,
                None,
                x,
                y,
                SIZE.0,
                SIZE.1,
                SWP_NOACTIVATE | SWP_NOZORDER,
            )
        }
        .expect("move test HWND");
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        // SAFETY: Owned test window handle.
        let _ = unsafe { DestroyWindow(self.0) };
    }
}

/// Glass that shows its backdrop as it is, inside the rim.
fn clear(frost: f32) -> GlassOptions {
    GlassOptions {
        look: LookParams {
            frost,
            tint: 0.0,
            refraction: 0.0,
            dispersion: 0.0,
            saturation: 1.0,
            rim_light: 0.0,
            grain: 0.0,
            ..LookParams::default()
        },
        cursor_sheen: 0.0,
        quality: QualityTier::Performance,
        ..GlassOptions::default()
    }
}

const CELL: u32 = 40;

/// The colour (BGRA) of the grid cell holding texel `(x, y)`.
fn cell(x: u32, y: u32) -> [u8; 4] {
    let (i, j) = (x / CELL, y / CELL);
    [
        (20 + i * 23) as u8,
        (30 + j * 29) as u8,
        ((i + j) % 2 * 180 + 40) as u8,
        255,
    ]
}

fn grid(w: u32, h: u32) -> BackdropImage {
    let bgra: Vec<u8> = (0..h)
        .flat_map(|y| (0..w).flat_map(move |x| cell(x, y)))
        .collect();
    BackdropImage::from_bgra(w, h, &bgra).expect("grid")
}

/// Draws twice, so that buffer 0 holds a whole drawn frame again, and reads it.
fn pixels(renderer: &mut GlassRenderer) -> Vec<u8> {
    for _ in 0..2 {
        renderer.backdrop_changed();
        assert!(renderer.render_frame(None).expect("render"));
    }
    // SAFETY: The view is live and views a 2D texture.
    let buffer: ID3D11Texture2D = unsafe {
        renderer
            .dcomp
            .backbuffer_rtv()
            .expect("rtv")
            .GetResource()
            .expect("resource")
    }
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

fn near(got: &[u8], want: [u8; 4], tolerance: u8) -> bool {
    got.iter()
        .zip(want)
        .all(|(a, b)| a.abs_diff(b) <= tolerance)
}

/// Checks every pixel away from the rim and from cell borders against the grid.
fn assert_shows(
    drawn: &[u8],
    picture: (u32, u32),
    area: ScreenRect,
    window: (i32, i32),
    what: &str,
) {
    let mut checked = 0;
    for y in (24..SIZE.1 - 24).step_by(3) {
        for x in (24..SIZE.0 - 24).step_by(3) {
            let texel = |pos: i32, start: i32, len: u32, side: u32| {
                (f64::from(pos - start) + 0.5) * f64::from(side) / f64::from(len)
            };
            let tx = texel(window.0 + x, area.left, area.width(), picture.0);
            let ty = texel(window.1 + y, area.top, area.height(), picture.1);
            // The cubic filter reads two texels each way.
            let inside = |t: f64, side: u32| {
                let cell = f64::from(CELL);
                t < -1.0 || t > f64::from(side) || (3.0..cell - 3.0).contains(&(t % cell))
            };
            if !inside(tx, picture.0) || !inside(ty, picture.1) {
                continue;
            }
            let clamp = |t: f64, side: u32| t.clamp(0.0, f64::from(side) - 1.0) as u32;
            let want = cell(clamp(tx, picture.0), clamp(ty, picture.1));
            let at = ((y * SIZE.0 + x) * 4) as usize;
            let got = &drawn[at..at + 4];
            assert!(
                near(got, want, 3),
                "{what} at ({x}, {y}): {got:?}, not {want:?}"
            );
            checked += 1;
        }
    }
    assert!(checked > 100, "{what}: only {checked} pixels checked");
}

#[test]
fn a_fixed_area_shows_the_part_behind_the_window_at_its_scale() {
    let window = Window::new();
    // (picture, area as x, y, width, height); the window is 200x120 at (300, 200).
    for (picture, (x, y, w, h)) in [
        ((400, 240), (200, 140, 400, 240)),
        ((800, 480), (200, 140, 400, 240)),
        ((200, 120), (220, 150, 400, 240)),
        // Partly off the area: the edge colour is held.
        ((200, 120), (380, 250, 200, 120)),
        ((200, 120), (180, 110, 200, 120)),
        // Wholly off it.
        ((160, 120), (900, 700, 160, 120)),
        ((160, 120), (-500, -500, 160, 120)),
    ] {
        let area = ScreenRect::from_xywh(x, y, w, h);
        let mut renderer = GlassRenderer::attach_image(
            window.hwnd(),
            &grid(picture.0, picture.1),
            BackdropArea::Screen(area),
            clear(0.0),
        )
        .expect("attach");
        let drawn = pixels(&mut renderer);
        let what = format!("{picture:?} over {area:?}");
        assert_shows(&drawn, picture, area, (300, 200), &what);
    }
}

#[test]
fn a_window_area_covers_the_window_and_follows_it() {
    let window = Window::new();
    for picture in [(400, 240), (200, 200), (480, 160), (100, 60)] {
        window.place(300, 200);
        let mut renderer = GlassRenderer::attach_image(
            window.hwnd(),
            &grid(picture.0, picture.1),
            BackdropArea::Window,
            clear(0.0),
        )
        .expect("attach");
        for (x, y) in [(300, 200), (-40, 33), (900, 500)] {
            window.place(x, y);
            let drawn = pixels(&mut renderer);
            let at = ScreenRect::from_xywh(x, y, SIZE.0, SIZE.1);
            let area = cover_rect(at, picture.0, picture.1).expect("area");
            assert_shows(&drawn, picture, area, (x, y), &format!("{picture:?}"));
        }
    }
}

const RED: [u8; 4] = [0, 0, 255, 255];
const BLUE: [u8; 4] = [255, 0, 0, 255];
const GREEN: [u8; 4] = [0, 255, 0, 255];

/// Green everywhere but a patch of the given size at the origin, red then blue.
fn patch(side: (u32, u32), patch: (u32, u32)) -> BackdropImage {
    let bgra: Vec<u8> = (0..side.1)
        .flat_map(|y| {
            (0..side.0).flat_map(move |x| match (x < patch.0, y < patch.1) {
                (true, true) if x < patch.0 / 2 => RED,
                (true, true) => BLUE,
                _ => GREEN,
            })
        })
        .collect();
    BackdropImage::from_bgra(side.0, side.1, &bgra).expect("patch")
}

#[test]
fn frost_blurs_the_part_behind_the_window_at_every_scale() {
    let window = Window::new();
    // The patch lies exactly behind the window; all around it is green.
    for scale in [1, 2, 4] {
        // `scale` 1: two texels a pixel; 2: one; 4: half.
        let texels = (SIZE.0 as u32 * 2 / scale, SIZE.1 as u32 * 2 / scale);
        let area = ScreenRect::from_xywh(300, 200, SIZE.0 * 3, SIZE.1 * 3);
        let picture = patch((texels.0 * 3, texels.1 * 3), texels);
        let mut renderer = GlassRenderer::attach_image(
            window.hwnd(),
            &picture,
            BackdropArea::Screen(area),
            clear(1.0),
        )
        .expect("attach");
        let drawn = pixels(&mut renderer);
        for (x, want) in [(25, RED), (175, BLUE)] {
            let at = ((60 * SIZE.0 + x) * 4) as usize;
            let got = &drawn[at..at + 4];
            assert!(near(got, want, 12), "scale {scale} at {x}: {got:?}");
        }
    }
}

#[test]
fn the_brightness_sample_reads_behind_the_window() {
    let window = Window::new();
    // The window's centre is the red-blue patch's left half; the picture's centre is green.
    let picture = patch((800, 480), (400, 200));
    let area = BackdropArea::Screen(ScreenRect::from_xywh(250, 150, 800, 480));
    for frost in [0.0, 1.0] {
        let mut options = clear(frost);
        options.look.frost = frost;
        let mut renderer =
            GlassRenderer::attach_image(window.hwnd(), &picture, area, options).expect("attach");
        assert!(renderer.sample_tiny_backdrop_bgra().is_none(), "no frame");
        assert!(renderer.render_frame(None).expect("render"));
        let sample = renderer.sample_tiny_backdrop_bgra().expect("sample");
        assert!(!sample.is_empty());
        for texel in sample.as_chunks::<4>().0 {
            assert!(near(texel, RED, 12), "frost {frost}: {texel:?}");
        }
    }
}

/// Leaves on the context what an app may: its texture as render target, and
/// states that would cull, cut off or mask everything we draw.
fn foul(d3d: &D3dContext, texture: &ID3D11Texture2D) {
    let raster = D3D11_RASTERIZER_DESC {
        FillMode: D3D11_FILL_SOLID,
        CullMode: D3D11_CULL_FRONT,
        ScissorEnable: true.into(),
        ..Default::default()
    };
    let blend = D3D11_BLEND_DESC::default(); // write mask 0
    let (mut view, mut rasterizer, mut blender) = (None, None, None);
    // SAFETY: Valid descriptors and out-slots; the texture has the render-target flag.
    unsafe {
        d3d.device
            .CreateRenderTargetView(texture, None, Some(&mut view))
            .expect("rtv");
        d3d.device
            .CreateRasterizerState(&raster, Some(&mut rasterizer))
            .expect("rasterizer");
        d3d.device
            .CreateBlendState(&blend, Some(&mut blender))
            .expect("blend");
        d3d.context.OMSetRenderTargets(Some(&[view]), None);
        d3d.context.RSSetState(&rasterizer.expect("rasterizer"));
        d3d.context.RSSetScissorRects(Some(&[RECT::default()]));
        d3d.context
            .OMSetBlendState(&blender.expect("blend"), None, u32::MAX);
    }
}

#[test]
fn the_apps_leftover_state_does_not_reach_the_glass() {
    let window = Window::new();
    let d3d = D3dContext::new().expect("device");
    let picture = grid(200, 120);
    let desc = D3D11_TEXTURE2D_DESC {
        Width: 200,
        Height: 120,
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Usage: D3D11_USAGE_DEFAULT,
        BindFlags: (D3D11_BIND_SHADER_RESOURCE.0 | D3D11_BIND_RENDER_TARGET.0) as u32,
        CPUAccessFlags: 0,
        MiscFlags: 0,
    };
    let data = D3D11_SUBRESOURCE_DATA {
        pSysMem: picture.bgra().as_ptr().cast(),
        SysMemPitch: 800,
        SysMemSlicePitch: 0,
    };
    let mut mine = None;
    // SAFETY: `data` holds 120 rows of 200 pixels.
    unsafe {
        d3d.device
            .CreateTexture2D(&desc, Some(&data), Some(&mut mine))
    }
    .expect("texture");
    let mine = mine.expect("texture");
    let area = ScreenRect::from_xywh(300, 200, 200, 120);
    let mut renderer =
        GlassRenderer::attach_texture(window.hwnd(), &mine, BackdropArea::Screen(area), clear(0.0))
            .expect("attach");
    for _ in 0..2 {
        foul(&d3d, &mine);
        renderer.backdrop_changed();
        assert!(renderer.render_frame(None).expect("render"));
    }
    foul(&d3d, &mine);
    let drawn = pixels(&mut renderer);
    assert_shows(&drawn, (200, 120), area, (300, 200), "fouled context");
}

// ---- attack ----

/// The colour in the middle of the pane.
fn middle(drawn: &[u8]) -> [u8; 4] {
    let at = ((SIZE.1 / 2 * SIZE.0 + SIZE.0 / 2) * 4) as usize;
    drawn[at..at + 4].try_into().expect("pixel")
}

fn flat(width: u32, height: u32, bgra: [u8; 4]) -> BackdropImage {
    BackdropImage::from_bgra(width, height, &bgra.repeat((width * height) as usize)).expect("flat")
}

#[test]
fn every_scale_and_offset_shows_the_right_part() {
    let window = Window::new();
    let mut cases = 0;
    // Picture texels per area pixel, as a fraction, times the area's own size.
    for (up, down) in [(1, 4), (1, 2), (1, 1), (2, 1), (4, 1), (3, 2)] {
        for (dx, dy) in [(0, 0), (-70, -40), (-199, -119), (90, 50), (-13, 61)] {
            let area = ScreenRect::from_xywh(300 + dx, 200 + dy, 400, 240);
            let picture = (400 * up / down, 240 * up / down);
            let mut renderer = GlassRenderer::attach_image(
                window.hwnd(),
                &grid(picture.0, picture.1),
                BackdropArea::Screen(area),
                clear(0.0),
            )
            .expect("attach");
            let drawn = pixels(&mut renderer);
            let what = format!("{picture:?} over {area:?}");
            assert_shows(&drawn, picture, area, (300, 200), &what);
            cases += 1;
        }
    }
    assert_eq!(cases, 30);
}

#[test]
fn a_flat_picture_stays_flat_at_every_size_quality_and_frost() {
    let window = Window::new();
    let colour = [200, 90, 30, 255];
    let off = ScreenRect::from_xywh(5000, 5000, 3, 3);
    let inside = ScreenRect::from_xywh(0, 0, 4000, 4000);
    let mut cases = 0;
    for (w, h) in [(1, 1), (1, 700), (700, 1), (2, 2), (333, 17), (4000, 3000)] {
        for area in [
            BackdropArea::Window,
            BackdropArea::Screen(off),
            BackdropArea::Screen(inside),
        ] {
            for frost in [0.0, 0.3, 1.0] {
                let mut renderer = GlassRenderer::attach_image(
                    window.hwnd(),
                    &flat(w, h, colour),
                    area,
                    clear(frost),
                )
                .expect("attach");
                let drawn = pixels(&mut renderer);
                for (x, y) in [(20, 20), (100, 60), (179, 99), (20, 99), (179, 20)] {
                    let at = ((y * SIZE.0 + x) * 4) as usize;
                    let got = &drawn[at..at + 4];
                    assert!(
                        near(got, colour, 3),
                        "{w}x{h} {area:?} frost {frost} at ({x}, {y}): {got:?}"
                    );
                }
                cases += 1;
            }
        }
    }
    assert_eq!(cases, 54);
}

#[test]
fn replacing_the_picture_never_shows_an_old_one() {
    let window = Window::new();
    let mut renderer = GlassRenderer::attach_image(
        window.hwnd(),
        &flat(8, 8, RED),
        BackdropArea::Window,
        clear(0.0),
    )
    .expect("attach");
    let sizes = [(8, 8), (64, 3), (8, 8), (1, 1), (64, 3), (500, 500)];
    for round in 0..48 {
        let (w, h) = sizes[round % sizes.len()];
        let colour = [(round * 37 % 256) as u8, (round * 91 % 256) as u8, 7, 255];
        // Now and then two pictures between two frames: the last one counts.
        if round % 5 == 0 {
            renderer
                .set_backdrop_image(&flat(3, 9, GREEN), BackdropArea::Window)
                .expect("set");
        }
        if round % 7 == 0 {
            renderer.set_solid_backdrop(Some([0.0, 0.0, 0.0]));
            assert!(renderer.render_frame(None).expect("render"));
        }
        renderer.options = clear(if round % 2 == 0 { 0.0 } else { 1.0 });
        renderer
            .set_backdrop_image(&flat(w, h, colour), BackdropArea::Window)
            .expect("set");
        renderer.set_solid_backdrop(None);
        assert!(renderer.render_frame(None).expect("render"), "{round}");
        assert!(!renderer.render_frame(None).expect("render"), "{round}");
        let got = middle(&pixels(&mut renderer));
        assert!(near(&got, colour, 3), "{round} {w}x{h}: {got:?}");
    }
}

/// An app texture filled with one texel; `mips` 0 is a full chain of which only
/// the top level is filled.
fn filled(d3d: &D3dContext, format: DXGI_FORMAT, texel: &[u8], mips: u32) -> ID3D11Texture2D {
    let (w, h) = (800u32, 480u32);
    let desc = D3D11_TEXTURE2D_DESC {
        Width: w,
        Height: h,
        MipLevels: mips,
        ArraySize: 1,
        Format: format,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Usage: D3D11_USAGE_DEFAULT,
        BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
        CPUAccessFlags: 0,
        MiscFlags: 0,
    };
    let bytes = texel.repeat((w * h) as usize);
    let mut made = None;
    // SAFETY: `bytes` holds level 0's `h` tight rows.
    unsafe {
        d3d.device
            .CreateTexture2D(&desc, None, Some(&mut made))
            .expect("texture");
        let made = made.as_ref().expect("texture");
        d3d.context.UpdateSubresource(
            made,
            0,
            None,
            bytes.as_ptr().cast(),
            w * texel.len() as u32,
            0,
        );
    }
    made.expect("texture")
}

#[test]
fn every_accepted_texture_shows_its_colour_with_and_without_mip_levels() {
    let window = Window::new();
    let d3d = D3dContext::new().expect("device");
    // Red 1.0, green 0.5, blue 0.0 in each format; BGRA on screen.
    let want = [0, 128, 255, 255];
    let half: Vec<u8> = [0x3c00u16, 0x3800, 0, 0x3c00]
        .iter()
        .flat_map(|v| v.to_le_bytes())
        .collect();
    let ten = (1023u32 | (512 << 10) | (3 << 30)).to_le_bytes();
    let formats: [(DXGI_FORMAT, &[u8]); 4] = [
        (DXGI_FORMAT_B8G8R8A8_UNORM, &[0, 128, 255, 255]),
        (DXGI_FORMAT_R8G8B8A8_UNORM, &[255, 128, 0, 255]),
        (DXGI_FORMAT_R10G10B10A2_UNORM, &ten),
        (DXGI_FORMAT_R16G16B16A16_FLOAT, &half),
    ];
    let mut wrong = Vec::new();
    let mut cases = 0;
    for (format, texel) in formats {
        for mips in [1, 0] {
            for frost in [0.0, 1.0] {
                let texture = filled(&d3d, format, texel, mips);
                let mut renderer = GlassRenderer::attach_texture(
                    window.hwnd(),
                    &texture,
                    BackdropArea::Window,
                    clear(frost),
                )
                .expect("attach");
                // Only an 8-bit buffer is read, so read the glass's own.
                let got = middle(&pixels_of_texture(&mut renderer, &d3d));
                let what = format!("{format:?} mips {mips} frost {frost}");
                if !near(&got, want, 3) {
                    wrong.push(format!("{what}: drawn {got:?}"));
                }
                // The sample is right, or there is none: never wrong numbers.
                match renderer.sample_tiny_backdrop_bgra() {
                    Some(sample) => {
                        if !sample.as_chunks::<4>().0.iter().all(|p| near(p, want, 3)) {
                            wrong.push(format!("{what}: sample {:?}", &sample[..4]));
                        }
                    }
                    None => {
                        let eight_bit = format == DXGI_FORMAT_B8G8R8A8_UNORM
                            || format == DXGI_FORMAT_R8G8B8A8_UNORM;
                        if eight_bit || frost > 0.0 {
                            wrong.push(format!("{what}: no sample"));
                        }
                    }
                }
                cases += 1;
            }
        }
    }
    assert_eq!(cases, 16);
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// `pixels` for a renderer on the app's device.
fn pixels_of_texture(renderer: &mut GlassRenderer, d3d: &D3dContext) -> Vec<u8> {
    let Capture::Still(source) = &renderer.capture else {
        panic!("a still renderer");
    };
    assert_eq!(source.device(), &d3d.device);
    pixels(renderer)
}

#[test]
fn a_resting_renderer_leaves_the_apps_state_alone() {
    let window = Window::new();
    let d3d = D3dContext::new().expect("device");
    let texture = filled(&d3d, DXGI_FORMAT_B8G8R8A8_UNORM, &[1, 2, 3, 255], 1);
    let mut renderer =
        GlassRenderer::attach_texture(window.hwnd(), &texture, BackdropArea::Window, clear(1.0))
            .expect("attach");
    assert!(renderer.render_frame(None).expect("render"));
    let blend = D3D11_BLEND_DESC::default();
    let mut mine = None;
    // SAFETY: Valid descriptor and out-slot.
    unsafe {
        d3d.device
            .CreateBlendState(&blend, Some(&mut mine))
            .expect("blend");
        d3d.context.OMSetBlendState(mine.as_ref(), None, u32::MAX);
    }
    for _ in 0..3 {
        assert!(!renderer.render_frame(None).expect("render"));
    }
    let mut kept = None;
    // SAFETY: Valid out-slot.
    unsafe { d3d.context.OMGetBlendState(Some(&mut kept), None, None) };
    assert_eq!(kept, mine);
}

#[test]
fn the_sample_stays_right_and_small_at_every_scale_and_window_size() {
    let window = Window::new();
    for (w, h) in [(1, 1), (5, 3), (400, 240), (4000, 2400)] {
        for (win_w, win_h) in [(1, 1), (3, 7), (200, 120), (640, 480)] {
            // SAFETY: Owned window.
            unsafe {
                SetWindowPos(
                    window.0,
                    None,
                    300,
                    200,
                    win_w,
                    win_h,
                    SWP_NOACTIVATE | SWP_NOZORDER,
                )
            }
            .expect("size");
            for frost in [0.0, 1.0] {
                let mut renderer = GlassRenderer::attach_image(
                    window.hwnd(),
                    &flat(w, h, RED),
                    BackdropArea::Window,
                    clear(frost),
                )
                .expect("attach");
                assert!(renderer.render_frame(None).expect("render"));
                let what = format!("{w}x{h} in {win_w}x{win_h} frost {frost}");
                let sample = renderer.sample_tiny_backdrop_bgra().expect(&what);
                assert!(!sample.is_empty(), "{what}");
                assert!(
                    sample.as_chunks::<4>().0.iter().all(|p| near(p, RED, 3)),
                    "{what}"
                );
                // A 4x4 pixel square holds at most this many texels a side.
                let side = (4 * w.div_ceil(win_w as u32).max(1)) as usize + 1;
                assert!(sample.len() <= side * side * 4, "{what}: {}", sample.len());
            }
        }
    }
}

#[test]
fn a_window_without_a_size_fails_or_waits_and_then_recovers() {
    let window = Window::new();
    let fixed = BackdropArea::Screen(ScreenRect::from_xywh(0, 0, 900, 900));
    let resize = |w, h| {
        // SAFETY: Owned window.
        unsafe {
            SetWindowPos(
                window.0,
                None,
                300,
                200,
                w,
                h,
                SWP_NOACTIVATE | SWP_NOZORDER,
            )
        }
        .expect("size");
    };
    for area in [BackdropArea::Window, fixed] {
        for drawn_first in [false, true] {
            resize(SIZE.0, SIZE.1);
            let mut renderer =
                GlassRenderer::attach_image(window.hwnd(), &flat(4, 4, RED), area, clear(0.0))
                    .expect("attach");
            if drawn_first {
                assert!(renderer.render_frame(None).expect("render"));
            }
            resize(0, 0);
            for _ in 0..3 {
                // An error or a skipped frame, never a panic.
                let _ = renderer.render_frame(None);
                let _ = renderer.sample_tiny_backdrop_bgra();
            }
            renderer
                .set_backdrop_image(&flat(4, 4, BLUE), area)
                .expect("set");
            let _ = renderer.render_frame(None);
            resize(SIZE.0, SIZE.1);
            assert!(renderer.render_frame(None).expect("render"), "{area:?}");
            let got = middle(&pixels(&mut renderer));
            assert!(near(&got, BLUE, 3), "{area:?} {drawn_first}: {got:?}");
        }
    }
}

#[test]
fn a_captured_window_takes_no_picture_and_redraws_on_request() {
    let window = Window::new();
    let mut renderer = GlassRenderer::attach(
        window.hwnd(),
        crate::types::CaptureConfig::default(),
        clear(0.0),
    )
    .expect("attach");
    let wait = Some(std::time::Duration::from_secs(5));
    assert!(renderer.render_frame(wait).expect("render"));
    assert_ne!(renderer.mode(), crate::types::CaptureMode::Still);
    let refused = renderer.set_backdrop_image(&flat(2, 2, RED), BackdropArea::Window);
    assert!(matches!(
        refused,
        Err(crate::types::CaptureError::Unsupported(_))
    ));
    renderer.sync_exclusions().expect("exclusions");
    for _ in 0..3 {
        renderer.backdrop_changed();
        assert!(renderer.render_frame(wait).expect("render"));
    }
    assert!(renderer.sample_tiny_backdrop_bgra().is_some());
}
