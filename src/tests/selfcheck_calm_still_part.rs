//! Calm glass without blur over a picture or texture shows the part of it that live glass shows.

use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_SHADER_RESOURCE, D3D11_CPU_ACCESS_READ, D3D11_MAP_READ, D3D11_MAPPED_SUBRESOURCE,
    D3D11_SUBRESOURCE_DATA, D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT, D3D11_USAGE_STAGING,
    ID3D11Texture2D,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, SWP_NOACTIVATE, SWP_NOZORDER, SetWindowPos, WS_EX_NOACTIVATE,
    WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_POPUP,
};
use windows::core::Interface;

use super::super::{GlassOptions, GlassRenderer};
use crate::backdrop::{BackdropArea, BackdropImage};
use crate::calm::CalmParams;
use crate::d3d::D3dContext;
use crate::look::LookParams;
use crate::types::{Hwnd, ScreenRect};

const SIZE: (u32, u32) = (400, 200);

struct Window(HWND);

impl Window {
    /// A hidden 200 x 120 window.
    fn new() -> Self {
        let ex = WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP;
        // SAFETY: The system `STATIC` class needs no registration; no handle is passed in.
        let hwnd = unsafe {
            CreateWindowExW(
                ex,
                windows_core::w!("STATIC"),
                windows_core::w!("vitrum-calm-still-part"),
                WS_POPUP,
                300,
                240,
                200,
                120,
                None,
                None,
                None,
                None,
            )
        }
        .expect("create test HWND");
        Self(hwnd)
    }

    fn place(&self, x: i32, width: i32) {
        let flags = SWP_NOACTIVATE | SWP_NOZORDER;
        // SAFETY: Owned window.
        unsafe { SetWindowPos(self.0, None, x, 240, width, 120, flags) }.expect("move");
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        // SAFETY: Owned test window handle.
        let _ = unsafe { DestroyWindow(self.0) };
    }
}

/// Black in the left half, white in the right one.
fn halves((width, height): (u32, u32)) -> Vec<u8> {
    (0..width * height)
        .flat_map(|i| {
            let grey = if i % width < width / 2 { 0 } else { 255 };
            [grey, grey, grey, 255]
        })
        .collect()
}

/// Clear glass over an app's texture of these [`SIZE`] rows.
fn over_texture(
    window: &Window,
    area: BackdropArea,
    bytes: &[u8],
) -> (GlassRenderer, D3dContext, ID3D11Texture2D) {
    let d3d = D3dContext::new().expect("device");
    let desc = D3D11_TEXTURE2D_DESC {
        Width: SIZE.0,
        Height: SIZE.1,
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
    let data = D3D11_SUBRESOURCE_DATA {
        pSysMem: bytes.as_ptr().cast(),
        SysMemPitch: SIZE.0 * 4,
        SysMemSlicePitch: 0,
    };
    let mut texture = None;
    // SAFETY: `data` points at the tight rows `desc` describes.
    unsafe {
        d3d.device
            .CreateTexture2D(&desc, Some(&data), Some(&mut texture))
    }
    .expect("texture");
    let texture = texture.expect("texture");
    let hwnd = Hwnd(window.0.0 as isize);
    let options = GlassOptions {
        look: LookParams {
            frost: 0.0,
            ..LookParams::default()
        },
        ..GlassOptions::default()
    };
    let renderer =
        GlassRenderer::attach_texture(hwnd, &texture, area, options).expect("glass over a texture");
    (renderer, d3d, texture)
}

fn rest(r: &mut GlassRenderer) -> usize {
    let (mut quiet, mut drawn) = (0, 0);
    while quiet < 20 {
        std::thread::sleep(std::time::Duration::from_millis(10));
        if r.render_frame(None).expect("frame") {
            (quiet, drawn) = (0, drawn + 1);
        } else {
            quiet += 1;
        }
        assert!(drawn < 500, "never rests");
    }
    drawn
}

/// The size of the calm history and its green at these parts of the width, halfway down.
fn history(r: &GlassRenderer, at: [f32; 2]) -> ((u32, u32), [u16; 2]) {
    let view = r.calm_gpu.as_ref().and_then(|c| c.shown.clone());
    let view = view.expect("a calm picture");
    let (device, context) = (r.capture.device(), r.capture.context());
    let mut desc = D3D11_TEXTURE2D_DESC::default();
    let mut staging = None;
    let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
    // SAFETY: the view's resource is a 2D texture of four 16 bit channels; the staging copy
    // has its size and is CPU readable, and the pixels read are inside it.
    unsafe {
        let texture: ID3D11Texture2D = view
            .GetResource()
            .expect("resource")
            .cast()
            .expect("texture");
        texture.GetDesc(&mut desc);
        desc.Usage = D3D11_USAGE_STAGING;
        desc.BindFlags = 0;
        desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
        device
            .CreateTexture2D(&desc, None, Some(&mut staging))
            .expect("staging");
        let staging = staging.expect("staging");
        context.CopyResource(&staging, &texture);
        context
            .Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))
            .expect("map");
        let row = (desc.Height / 2) as usize * mapped.RowPitch as usize;
        let green = at.map(|x| {
            let at = row + (desc.Width as f32 * x) as usize * 8 + 2;
            mapped.pData.cast::<u8>().add(at).cast::<u16>().read()
        });
        context.Unmap(&staging, 0);
        ((desc.Width, desc.Height), green)
    }
}

#[test]
fn a_texture_is_cut_where_the_window_lies_on_it_at_any_scale_and_past_its_edges() {
    const W: u16 = u16::MAX;
    let screen = |x, w| BackdropArea::Screen(ScreenRect::from_xywh(x, 200, w, 200));
    let calm = CalmParams {
        seconds: 0.1,
        hold: false,
    };
    // The window spans x 300..500 and is read at x 320 and 480.
    let cases = [
        ("one to one", screen(200, 400), [0, W]),
        ("shrunk", screen(300, 100), [0, W]),
        ("grown", screen(-400, 1600), [0, W]),
        ("over the left edge", screen(400, 400), [0, 0]),
        ("over the right edge", screen(100, 300), [W, W]),
        ("wholly right of it", screen(0, 100), [W, W]),
        ("wholly left of it", screen(900, 100), [0, 0]),
    ];
    for (name, area, want) in cases {
        let window = Window::new();
        let (mut r, _app, _texture) = over_texture(&window, area, &halves(SIZE));
        r.set_calm(calm);
        rest(&mut r);
        assert_eq!(history(&r, [0.1, 0.9]), ((200, 120), want), "{name}");
    }
}

#[test]
fn a_resized_window_and_calm_turned_on_again_cut_the_picture_anew() {
    let window = Window::new();
    let area = BackdropArea::Screen(ScreenRect::from_xywh(200, 200, 400, 200));
    let (mut r, _app, _texture) = over_texture(&window, area, &halves(SIZE));
    let calm = CalmParams {
        seconds: 0.1,
        hold: false,
    };
    r.set_calm(calm);
    rest(&mut r);
    // Read at parts of the width: x 320 and 480, then 310 and 390, then 410 and 570.
    window.place(300, 100);
    rest(&mut r);
    assert_eq!(history(&r, [0.1, 0.9]), ((100, 120), [0, 0]));
    r.set_calm(CalmParams::default());
    window.place(390, 200);
    rest(&mut r);
    r.set_calm(calm);
    rest(&mut r);
    assert_eq!(history(&r, [0.1, 0.9]), ((200, 120), [u16::MAX, u16::MAX]));
}

/// A late answer of the graphics card puts off the drawing of a change by a tick.
#[test]
fn a_change_drawn_a_tick_late_is_followed_from_its_start() {
    let window = Window::new();
    let area = BackdropArea::Screen(ScreenRect::from_xywh(200, 200, 400, 200));
    let (mut r, _d3d, _texture) = over_texture(&window, area, &halves(SIZE));
    r.set_calm(CalmParams {
        seconds: 0.1,
        hold: false,
    });
    rest(&mut r);
    // Longer than it takes to catch up.
    std::thread::sleep(std::time::Duration::from_millis(1200));
    assert!(!r.render_frame(None).expect("frame"));
    let calm = r.calm_gpu.as_mut().expect("calm is on");
    calm.pass.note_new_backdrop();
    let drawn = rest(&mut r);
    assert!(drawn > 5, "jumps to the change in {drawn} frames");
}

#[test]
fn a_picture_of_another_scale_is_followed_in_steps() {
    let window = Window::new();
    let area = BackdropArea::Screen(ScreenRect::from_xywh(200, 200, 400, 200));
    let old = BackdropImage::from_bgra(SIZE.0, SIZE.1, &halves(SIZE)).expect("picture");
    let white = BackdropImage::from_rgba(8, 4, &[255; 8 * 4 * 4]).expect("picture");
    let look = LookParams {
        frost: 0.0,
        ..LookParams::default()
    };
    let options = GlassOptions {
        look,
        ..GlassOptions::default()
    };
    let mut r = GlassRenderer::attach_image(Hwnd(window.0.0 as isize), &old, area, options)
        .expect("glass over a picture");
    r.set_calm(CalmParams {
        seconds: 0.3,
        hold: false,
    });
    rest(&mut r);
    r.set_backdrop_image(&white, area).expect("new picture");
    assert!(r.render_frame(None).expect("frame"));
    let (_, [left, _]) = history(&r, [0.1, 0.9]);
    assert!(left < 1000, "jumped to {left}");
    assert!(rest(&mut r) >= 5);
    assert_eq!(history(&r, [0.1, 0.9]).1, [u16::MAX; 2]);
}

#[test]
fn at_one_to_one_inside_the_picture_every_texel_is_taken_as_it_is() {
    let grey = |x: u32, y: u32| ((x * 7 + y * 13) % 256) as u8;
    let bytes: Vec<u8> = (0..SIZE.0 * SIZE.1)
        .flat_map(|i| {
            let v = grey(i % SIZE.0, i / SIZE.0);
            [v, v, v, 255]
        })
        .collect();
    let window = Window::new();
    let area = BackdropArea::Screen(ScreenRect::from_xywh(200, 200, 400, 200));
    let (mut r, _app, _texture) = over_texture(&window, area, &bytes);
    r.set_calm(CalmParams {
        seconds: 0.1,
        hold: false,
    });
    rest(&mut r);
    // The window starts at texel (100, 40), and the row read is its 60th.
    for x in [0, 1, 37, 100, 198] {
        let (_, got) = history(&r, [x, x + 1].map(|x| (x as f32 + 0.5) / 200.0));
        let want = [x, x + 1].map(|x| u16::from(grey(100 + x, 100)) * 257);
        assert_eq!(got, want, "window pixel {x}");
    }
}
