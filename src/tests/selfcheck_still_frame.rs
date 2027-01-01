use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE, D3D11_CPU_ACCESS_READ,
    D3D11_CPU_ACCESS_WRITE, D3D11_SUBRESOURCE_DATA, D3D11_TEXTURE2D_DESC, D3D11_USAGE,
    D3D11_USAGE_DEFAULT, D3D11_USAGE_DYNAMIC, D3D11_USAGE_IMMUTABLE, D3D11_USAGE_STAGING,
    ID3D11Texture2D,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_R8_UNORM, DXGI_FORMAT_R8G8B8A8_UNORM,
    DXGI_FORMAT_R10G10B10A2_UNORM, DXGI_FORMAT_R16G16B16A16_FLOAT, DXGI_SAMPLE_DESC,
};
use windows_core::{IUnknown, Interface};

use super::CapturedFrame;
use crate::d3d::D3dContext;
use crate::types::{ScreenRect, TextureRegion};

fn texture(d3d: &D3dContext, width: u32, height: u32) -> ID3D11Texture2D {
    let desc = D3D11_TEXTURE2D_DESC {
        Width: width,
        Height: height,
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Usage: D3D11_USAGE_DEFAULT,
        BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
        ..Default::default()
    };
    let mut out = None;
    // SAFETY: `desc` is complete and `out` is a valid out slot.
    unsafe { d3d.device.CreateTexture2D(&desc, None, Some(&mut out)) }.expect("CreateTexture2D");
    out.expect("texture")
}

/// The public COM reference count of `texture`.
fn refs(texture: &ID3D11Texture2D) -> u32 {
    let raw = texture.as_raw();
    // SAFETY: `raw` is the live COM pointer of `texture`; borrowing adds no reference.
    let unknown = unsafe { IUnknown::from_raw_borrowed(&raw) }.expect("non-null");
    // SAFETY: AddRef and Release are balanced on a live object.
    unsafe {
        (unknown.vtable().AddRef)(unknown.as_raw());
        (unknown.vtable().Release)(unknown.as_raw())
    }
}

fn rect(left: i32, top: i32, right: i32, bottom: i32) -> ScreenRect {
    ScreenRect {
        left,
        top,
        right,
        bottom,
    }
}

fn size_of(frame: &CapturedFrame) -> (u32, u32) {
    let mut desc = D3D11_TEXTURE2D_DESC::default();
    // SAFETY: the frame's texture is live.
    unsafe { frame.texture().GetDesc(&mut desc) };
    (desc.Width, desc.Height)
}

#[test]
fn a_texture_becomes_a_frame_over_the_given_area() {
    let d3d = D3dContext::new().expect("device");
    let areas = [
        rect(0, 0, 1920, 1080),
        rect(-2560, -100, -640, 980),
        rect(5, 5, 6, 6),
        rect(0, 0, 0, 0),
        rect(10, 10, -10, -10),
        rect(i32::MIN, i32::MIN, i32::MAX, i32::MAX),
    ];
    for (width, height) in [(1, 1), (7, 3), (3, 7), (256, 1)] {
        for area in areas {
            let tex = texture(&d3d, width, height);
            let raw = tex.as_raw();
            let frame = CapturedFrame::from_texture(tex, area);

            let case = format!("{width}x{height} {area:?}");
            assert_eq!((frame.width(), frame.height()), (width, height), "{case}");
            assert_eq!(frame.monitor_rect(), area, "{case}");
            assert_eq!(frame.texture().as_raw(), raw, "{case}");
            assert!(frame.dirty_regions().is_none(), "{case}");
        }
    }
}

#[test]
fn the_frame_alone_keeps_the_texture_alive() {
    let d3d = D3dContext::new().expect("device");
    let mine = texture(&d3d, 7, 3);
    let frame = CapturedFrame::from_texture(mine.clone(), rect(0, 0, 100, 50));
    assert_eq!(refs(&mine), 2);
    drop(mine);
    assert_eq!(refs(frame.texture()), 1);
    assert_eq!(size_of(&frame), (7, 3));

    let watch = frame.texture().clone();
    assert_eq!(refs(&watch), 2);
    drop(frame);
    assert_eq!(refs(&watch), 1);
}

#[test]
fn set_area_moves_the_frame_and_nothing_else() {
    let d3d = D3dContext::new().expect("device");
    let tex = texture(&d3d, 7, 3);
    let raw = tex.as_raw();
    let mut frame = CapturedFrame::from_texture(tex, rect(0, 0, 100, 50));
    for area in [
        rect(-300, 20, 500, 620),
        rect(-300, 20, 500, 620),
        rect(0, 0, 0, 0),
        rect(0, 0, 100, 50),
    ] {
        frame.set_area(area);
        assert_eq!(frame.monitor_rect(), area);
        assert_eq!((frame.width(), frame.height()), (7, 3));
        assert_eq!(size_of(&frame), (7, 3));
        assert_eq!(frame.texture().as_raw(), raw);
        assert_eq!(refs(frame.texture()), 1);
        assert!(frame.dirty_regions().is_none());
    }
}

struct Kind {
    format: DXGI_FORMAT,
    usage: D3D11_USAGE,
    bind: u32,
    cpu: u32,
    mips: u32,
    layers: u32,
    samples: u32,
}

#[test]
fn any_kind_of_texture_reports_its_own_top_level_size() {
    let d3d = D3dContext::new().expect("device");
    let srv = D3D11_BIND_SHADER_RESOURCE.0 as u32;
    let target = D3D11_BIND_RENDER_TARGET.0 as u32;
    let plain = |format| Kind {
        format,
        usage: D3D11_USAGE_DEFAULT,
        bind: srv,
        cpu: 0,
        mips: 1,
        layers: 1,
        samples: 1,
    };
    let bgra = DXGI_FORMAT_B8G8R8A8_UNORM;
    let kinds = [
        plain(bgra),
        plain(DXGI_FORMAT_R8G8B8A8_UNORM),
        plain(DXGI_FORMAT_R16G16B16A16_FLOAT),
        plain(DXGI_FORMAT_R10G10B10A2_UNORM),
        plain(DXGI_FORMAT_R8_UNORM),
        Kind {
            mips: 0,
            ..plain(bgra)
        },
        Kind {
            layers: 3,
            ..plain(bgra)
        },
        Kind {
            bind: target,
            samples: 4,
            ..plain(bgra)
        },
        Kind {
            usage: D3D11_USAGE_DYNAMIC,
            cpu: D3D11_CPU_ACCESS_WRITE.0 as u32,
            ..plain(bgra)
        },
        Kind {
            usage: D3D11_USAGE_STAGING,
            bind: 0,
            cpu: D3D11_CPU_ACCESS_READ.0 as u32,
            ..plain(bgra)
        },
    ];
    let sizes = [
        (1, 1),
        (2, 1),
        (1, 2),
        (255, 257),
        (4096, 1),
        (1, 4096),
        (16384, 2),
        (2, 16384),
    ];
    let mut cases = 0;
    for (index, kind) in kinds.iter().enumerate() {
        for (width, height) in sizes {
            let desc = D3D11_TEXTURE2D_DESC {
                Width: width,
                Height: height,
                MipLevels: kind.mips,
                ArraySize: kind.layers,
                Format: kind.format,
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: kind.samples,
                    Quality: 0,
                },
                Usage: kind.usage,
                BindFlags: kind.bind,
                CPUAccessFlags: kind.cpu,
                ..Default::default()
            };
            let case = format!("kind {index} at {width}x{height}");
            let mut out = None;
            // SAFETY: `desc` is complete and `out` is a valid out slot.
            unsafe { d3d.device.CreateTexture2D(&desc, None, Some(&mut out)) }.expect(&case);
            let tex: ID3D11Texture2D = out.expect(&case);
            let raw = tex.as_raw();
            let frame = CapturedFrame::from_texture(tex, rect(-7, -7, 7, 7));

            assert_eq!((frame.width(), frame.height()), (width, height), "{case}");
            assert_eq!(frame.texture().as_raw(), raw, "{case}");
            assert_eq!(refs(frame.texture()), 1, "{case}");
            cases += 1;
        }
    }
    assert_eq!(cases, 80);
}

#[test]
fn the_pixels_are_never_written() {
    let d3d = D3dContext::new().expect("device");
    let (width, height) = (13_u32, 9_u32);
    let pixels: Vec<u8> = (0..width * height * 4).map(|i| (i * 7 + 3) as u8).collect();
    let region = TextureRegion {
        x: 0,
        y: 0,
        width,
        height,
    };
    for usage in [D3D11_USAGE_DEFAULT, D3D11_USAGE_IMMUTABLE] {
        let desc = D3D11_TEXTURE2D_DESC {
            Width: width,
            Height: height,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: usage,
            BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
            ..Default::default()
        };
        let data = D3D11_SUBRESOURCE_DATA {
            pSysMem: pixels.as_ptr().cast(),
            SysMemPitch: width * 4,
            SysMemSlicePitch: 0,
        };
        let mut out = None;
        // SAFETY: `data` points at `height` rows of `width * 4` bytes that outlive the call.
        unsafe {
            d3d.device
                .CreateTexture2D(&desc, Some(&data), Some(&mut out))
        }
        .expect("CreateTexture2D");
        let tex: ID3D11Texture2D = out.expect("texture");
        let mut frame = CapturedFrame::from_texture(tex.clone(), rect(0, 0, 13, 9));
        frame.set_area(rect(-50, -50, 50, 50));
        let through_frame = d3d.readback_region_bgra(frame.texture(), region);
        assert_eq!(
            through_frame.expect("readback"),
            pixels,
            "usage {}",
            usage.0
        );
        drop(frame);
        let after = d3d.readback_region_bgra(&tex, region);
        assert_eq!(after.expect("readback"), pixels, "usage {}", usage.0);
    }
}

#[test]
fn frames_over_one_texture_are_independent() {
    let d3d = D3dContext::new().expect("device");
    let tex = texture(&d3d, 7, 3);
    let mut first = CapturedFrame::from_texture(tex.clone(), rect(0, 0, 1, 1));
    let second = CapturedFrame::from_texture(tex.clone(), rect(2, 2, 3, 3));
    assert_eq!(refs(&tex), 3);
    first.set_area(rect(4, 4, 5, 5));
    assert_eq!(second.monitor_rect(), rect(2, 2, 3, 3));
    drop(first);
    assert_eq!(refs(&tex), 2);
    drop(tex);
    drop(d3d);
    assert_eq!(refs(second.texture()), 1);
    assert_eq!(size_of(&second), (7, 3));
    assert_eq!((second.width(), second.height()), (7, 3));
}
