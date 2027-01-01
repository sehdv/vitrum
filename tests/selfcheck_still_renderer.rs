//! Glass over a picture or the app's own texture, through the public API.

use std::time::Duration;

use vitrum::{
    BackdropArea, BackdropImage, CaptureError, CaptureMode, GlassOptions, GlassRenderer, Hwnd,
    ScreenRect,
};
use windows::Win32::Foundation::{HMODULE, HWND};
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_R8_UNORM, DXGI_FORMAT_R16G16B16A16_FLOAT,
    DXGI_SAMPLE_DESC,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, SWP_NOACTIVATE, SWP_NOZORDER, SetWindowPos, WS_EX_NOACTIVATE,
    WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_POPUP,
};

struct Window(HWND);

impl Window {
    fn new() -> Self {
        // SAFETY: The system `STATIC` class needs no registration; no handle is passed in.
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP,
                windows_core::w!("STATIC"),
                windows_core::w!("vitrum-still-api"),
                WS_POPUP,
                100,
                100,
                160,
                90,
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

    fn place(&self, x: i32, y: i32, w: i32, h: i32) {
        // SAFETY: Owned window.
        unsafe { SetWindowPos(self.0, None, x, y, w, h, SWP_NOACTIVATE | SWP_NOZORDER) }
            .expect("move test HWND");
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        // SAFETY: Owned test window handle.
        let _ = unsafe { DestroyWindow(self.0) };
    }
}

fn picture(w: u32, h: u32) -> BackdropImage {
    let bgra: Vec<u8> = (0..w * h * 4).map(|i| (i % 251) as u8).collect();
    BackdropImage::from_bgra(w, h, &bgra).expect("picture")
}

/// A device as an app might make it, without any creation flag.
fn device() -> (ID3D11Device, ID3D11DeviceContext) {
    let (mut device, mut context) = (None, None);
    for driver in [D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP] {
        // SAFETY: Valid out-pointers, default adapter and feature levels.
        let made = unsafe {
            D3D11CreateDevice(
                None,
                driver,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_FLAG(0),
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )
        };
        if made.is_ok() {
            break;
        }
    }
    (device.expect("device"), context.expect("context"))
}

fn texture(
    device: &ID3D11Device,
    format: DXGI_FORMAT,
    bytes_per_texel: u32,
    bind: D3D11_BIND_FLAG,
) -> (ID3D11Texture2D, Vec<u8>) {
    let bytes: Vec<u8> = (0..8 * 4 * bytes_per_texel)
        .map(|i| (i % 61) as u8)
        .collect();
    let desc = D3D11_TEXTURE2D_DESC {
        Width: 8,
        Height: 4,
        MipLevels: 1,
        ArraySize: 1,
        Format: format,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Usage: D3D11_USAGE_DEFAULT,
        BindFlags: bind.0 as u32,
        CPUAccessFlags: 0,
        MiscFlags: 0,
    };
    let data = D3D11_SUBRESOURCE_DATA {
        pSysMem: bytes.as_ptr().cast(),
        SysMemPitch: 8 * bytes_per_texel,
        SysMemSlicePitch: 0,
    };
    let mut made = None;
    // SAFETY: `data` holds the 4 rows that `desc` describes.
    unsafe { device.CreateTexture2D(&desc, Some(&data), Some(&mut made)) }.expect("texture");
    (made.expect("texture"), bytes)
}

fn contents(device: &ID3D11Device, context: &ID3D11DeviceContext, t: &ID3D11Texture2D) -> Vec<u8> {
    let mut desc = D3D11_TEXTURE2D_DESC::default();
    // SAFETY: `t` is live.
    unsafe { t.GetDesc(&mut desc) };
    let texel = if desc.Format == DXGI_FORMAT_R16G16B16A16_FLOAT {
        8
    } else {
        4
    };
    let row = (desc.Width * texel) as usize;
    desc.Usage = D3D11_USAGE_STAGING;
    desc.BindFlags = 0;
    desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
    let mut staging = None;
    let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
    // SAFETY: Same device, size and format; the mapping covers `Height` pitched rows.
    unsafe {
        device
            .CreateTexture2D(&desc, None, Some(&mut staging))
            .expect("staging");
        let staging = staging.expect("staging");
        context.CopyResource(&staging, t);
        context
            .Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))
            .expect("map");
        let out = (0..desc.Height as usize)
            .flat_map(|y| {
                let start = mapped.pData.cast::<u8>().add(y * mapped.RowPitch as usize);
                std::slice::from_raw_parts(start, row).to_vec()
            })
            .collect();
        context.Unmap(&staging, 0);
        out
    }
}

fn draws(renderer: &mut GlassRenderer) -> bool {
    renderer
        .render_frame(Some(Duration::from_millis(100)))
        .expect("render")
}

/// Exactly one frame, then rest.
fn once(renderer: &mut GlassRenderer, what: &str) {
    assert!(draws(renderer), "{what}");
    assert!(!draws(renderer), "{what}: at rest");
}

fn check_still(renderer: &mut GlassRenderer) {
    assert_eq!(renderer.mode(), CaptureMode::Still);
    assert!(!renderer.is_capture_closed());
    renderer.sync_exclusions().expect("nothing to exclude");
    assert!(!renderer.set_min_update_interval(Duration::from_millis(16)));
}

#[test]
fn a_picture_draws_once_per_change_and_rests_otherwise() {
    let window = Window::new();
    let fixed = BackdropArea::Screen(ScreenRect::from_xywh(0, 0, 640, 480));
    for area in [BackdropArea::Window, fixed] {
        window.place(100, 100, 160, 90);
        let mut renderer = GlassRenderer::attach_image(
            window.hwnd(),
            &picture(32, 16),
            area,
            GlassOptions::default(),
        )
        .expect("attach");
        check_still(&mut renderer);
        once(&mut renderer, "first");
        assert!(renderer.sample_tiny_backdrop_bgra().is_some());

        renderer.trim_vram();
        assert!(!draws(&mut renderer), "after trim");
        window.place(130, 120, 160, 90);
        once(&mut renderer, "move");
        window.place(130, 120, 300, 200);
        once(&mut renderer, "resize");
        renderer.backdrop_changed();
        once(&mut renderer, "changed");
        for (w, h) in [(32, 16), (7, 9), (1, 1)] {
            renderer
                .set_backdrop_image(&picture(w, h), area)
                .expect("set");
            once(&mut renderer, "new picture");
        }
        renderer.set_solid_backdrop(Some([1.0, 0.0, 0.0]));
        once(&mut renderer, "solid");
        renderer.set_solid_backdrop(None);
        once(&mut renderer, "picture again");
    }
}

#[test]
fn a_texture_draws_on_the_apps_device_and_is_never_written() {
    let window = Window::new();
    let (device, context) = device();
    for (format, size) in [
        (DXGI_FORMAT_B8G8R8A8_UNORM, 4),
        (DXGI_FORMAT_R16G16B16A16_FLOAT, 8),
    ] {
        let (mine, bytes) = texture(&device, format, size, D3D11_BIND_SHADER_RESOURCE);
        let mut renderer = GlassRenderer::attach_texture(
            window.hwnd(),
            &mine,
            BackdropArea::Window,
            GlassOptions::default(),
        )
        .expect("attach");
        check_still(&mut renderer);
        once(&mut renderer, "first");
        let _ = renderer.sample_tiny_backdrop_bgra();

        let refused = renderer.set_backdrop_image(&picture(8, 4), BackdropArea::Window);
        assert!(matches!(refused, Err(CaptureError::Unsupported(_))));
        assert!(!draws(&mut renderer), "a refused picture");
        renderer.backdrop_changed();
        once(&mut renderer, "changed");
        assert_eq!(contents(&device, &context, &mine), bytes, "{format:?}");
    }
}

#[test]
fn an_unusable_texture_is_refused() {
    let window = Window::new();
    let (device, _context) = device();
    for (format, size, bind) in [
        (DXGI_FORMAT_R8_UNORM, 1, D3D11_BIND_SHADER_RESOURCE),
        (DXGI_FORMAT_B8G8R8A8_UNORM, 4, D3D11_BIND_RENDER_TARGET),
    ] {
        let (mine, _) = texture(&device, format, size, bind);
        let got = GlassRenderer::attach_texture(
            window.hwnd(),
            &mine,
            BackdropArea::Window,
            GlassOptions::default(),
        );
        assert!(
            matches!(got, Err(CaptureError::Unsupported(_))),
            "{format:?}"
        );
    }
}

#[test]
fn an_empty_fixed_area_is_an_error_and_not_a_silent_blank() {
    let window = Window::new();
    let empty = BackdropArea::Screen(ScreenRect::from_xywh(10, 10, 0, 50));
    let mut renderer = GlassRenderer::attach_image(
        window.hwnd(),
        &picture(4, 4),
        empty,
        GlassOptions::default(),
    )
    .expect("attach");
    for _ in 0..2 {
        assert!(matches!(
            renderer.render_frame(None),
            Err(CaptureError::EmptyRegion)
        ));
    }
    renderer
        .set_backdrop_image(&picture(4, 4), BackdropArea::Window)
        .expect("set");
    once(&mut renderer, "a real area");
    renderer
        .set_backdrop_image(&picture(4, 4), empty)
        .expect("set");
    assert!(matches!(
        renderer.render_frame(None),
        Err(CaptureError::EmptyRegion)
    ));
}
