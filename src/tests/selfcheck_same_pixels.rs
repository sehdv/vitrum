//! Attacks on the comparison: an answer that belongs to another draw, neighbouring values,
//! regions at every edge, and state left by others.

use std::time::Duration;

use windows::Win32::Foundation::{HMODULE, RECT};
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_WARP;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_SHADER_RESOURCE, D3D11_BLEND_DESC, D3D11_CULL_FRONT, D3D11_FILL_SOLID,
    D3D11_RASTERIZER_DESC, D3D11_SDK_VERSION, D3D11_SUBRESOURCE_DATA, D3D11_TEXTURE2D_DESC,
    D3D11_USAGE_DEFAULT, D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11Texture2D,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT, DXGI_SAMPLE_DESC};

use super::*;
use crate::d3d::D3dContext;

/// Long enough that a false answer is never a timeout.
const LONG: Duration = Duration::from_secs(20);
const BGRA: DXGI_FORMAT = DXGI_FORMAT_B8G8R8A8_UNORM;

/// WARP and the graphics card. CI has no graphics card, so both are WARP there.
fn devices() -> [(ID3D11Device, ID3D11DeviceContext); 2] {
    let (mut device, mut context) = (None, None);
    // SAFETY: Valid local out-slots; WARP needs no adapter.
    unsafe {
        D3D11CreateDevice(
            None,
            D3D_DRIVER_TYPE_WARP,
            HMODULE::default(),
            Default::default(),
            None,
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            Some(&mut context),
        )
    }
    .expect("WARP device");
    let hardware = D3dContext::new().expect("D3D11 device");
    [
        (device.expect("device"), context.expect("context")),
        (hardware.device, hardware.context),
    ]
}

fn image(
    device: &ID3D11Device,
    format: DXGI_FORMAT,
    w: u32,
    h: u32,
    pixels: &[u8],
) -> ID3D11Texture2D {
    assert_eq!(pixels.len() % (w * h) as usize, 0);
    let desc = D3D11_TEXTURE2D_DESC {
        Width: w,
        Height: h,
        MipLevels: 1,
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
    let init = D3D11_SUBRESOURCE_DATA {
        pSysMem: pixels.as_ptr().cast(),
        SysMemPitch: (pixels.len() / h as usize) as u32,
        SysMemSlicePitch: 0,
    };
    let mut texture = None;
    // SAFETY: `pixels` holds every row of `desc`.
    unsafe { device.CreateTexture2D(&desc, Some(&init), Some(&mut texture)) }.expect("texture");
    texture.expect("non-null texture")
}

fn rect(x: u32, y: u32, width: u32, height: u32) -> TextureRegion {
    TextureRegion {
        x,
        y,
        width,
        height,
    }
}

#[test]
fn an_answer_still_pending_is_never_given_to_the_next_question() {
    for (device, context) in devices() {
        for (size, rounds) in [(1u32, 400), (64, 400), (1024, 40)] {
            let len = (size * size * 4) as usize;
            let equal = image(&device, BGRA, size, size, &vec![7; len]);
            let other = image(&device, BGRA, size, size, &vec![8; len]);
            let region = rect(0, 0, size, size);
            let mut pixels = SamePixels::new(&device).expect("new");
            pixels.keep(&context, &equal, region);
            for round in 0..rounds {
                let ask = |texture, wait| pixels.same_within(&context, texture, region, wait);
                ask(&equal, Duration::ZERO);
                assert!(!ask(&other, LONG), "{size} round {round}, one left over");
                ask(&other, Duration::ZERO);
                assert!(ask(&equal, LONG), "{size} round {round}, one left over");
                assert!(!ask(&other, LONG), "{size} round {round}");
                assert!(ask(&equal, LONG), "{size} round {round}");
                assert!(
                    !ask(&other, Duration::ZERO),
                    "{size} round {round}, no wait"
                );
            }
        }
    }
}

/// Keeps one pixel of a row and asks about its neighbour, which holds another value.
fn each_neighbour_differs(format: DXGI_FORMAT, row: &[u8], count: u32) {
    for (device, context) in devices() {
        let texture = image(&device, format, count, 1, row);
        let mut pixels = SamePixels::new(&device).expect("new");
        for x in 0..count - 1 {
            pixels.keep(&context, &texture, rect(x, 0, 1, 1));
            assert!(
                pixels.same_within(&context, &texture, rect(x, 0, 1, 1), LONG),
                "{format:?} pixel {x} against itself"
            );
            assert!(
                !pixels.same_within(&context, &texture, rect(x + 1, 0, 1, 1), LONG),
                "{format:?} pixel {x} against the next"
            );
        }
    }
}

#[test]
fn every_neighbouring_8_and_10_bit_value_differs() {
    let bytes: Vec<u8> = (0..=255u8).flat_map(|v| [v, v, v, 255]).collect();
    for format in [BGRA, DXGI_FORMAT_R8G8B8A8_UNORM_SRGB] {
        each_neighbour_differs(format, &bytes, 256);
    }
    for shift in [0, 10, 20] {
        let row: Vec<u8> = (0..1024u32)
            .flat_map(|v| (v << shift).to_le_bytes())
            .collect();
        each_neighbour_differs(DXGI_FORMAT_R10G10B10A2_UNORM, &row, 1024);
    }
}

#[test]
fn regions_at_every_edge_match_only_the_same_pixels() {
    const W: u32 = 7;
    const H: u32 = 5;
    // Every pixel holds its own number, so two regions are equal only when they are one.
    let data: Vec<u8> = (0..W * H).flat_map(|i| [i as u8, 1, 2, 3]).collect();
    let cut = |r: TextureRegion| {
        (r.x < W && r.y < H && r.width > 0 && r.height > 0)
            .then(|| (r.x, r.y, r.width.min(W - r.x), r.height.min(H - r.y)))
    };
    let mut regions = Vec::new();
    for x in [0, 1, W - 1, W, u32::MAX] {
        for y in [0, H - 1, H] {
            for width in [0, 1, W, u32::MAX] {
                for height in [0, 1, H + 1] {
                    regions.push(rect(x, y, width, height));
                }
            }
        }
    }
    assert_eq!(regions.len(), 180);
    let (device, context) = devices().into_iter().next().expect("WARP");
    let texture = image(&device, BGRA, W, H, &data);
    let mut pixels = SamePixels::new(&device).expect("new");
    let mut equal = 0;
    for &kept in &regions {
        pixels.keep(&context, &texture, kept);
        for &asked in &regions {
            let expected = cut(kept).is_some() && cut(kept) == cut(asked);
            equal += u32::from(expected);
            assert_eq!(
                pixels.same_within(&context, &texture, asked, LONG),
                expected,
                "kept {kept:?}, asked {asked:?}"
            );
        }
    }
    assert!(equal > 100, "{equal}");
}

#[test]
fn state_left_by_others_does_not_change_the_answer() {
    for (device, context) in devices() {
        let equal = image(&device, BGRA, 8, 8, &[7; 256]);
        let other = image(&device, BGRA, 8, 8, &[8; 256]);
        let region = rect(0, 0, 8, 8);
        let mut pixels = SamePixels::new(&device).expect("new");
        pixels.keep(&context, &equal, region);

        let mut no_writes = None;
        let culling = D3D11_RASTERIZER_DESC {
            FillMode: D3D11_FILL_SOLID,
            CullMode: D3D11_CULL_FRONT,
            DepthClipEnable: true.into(),
            ..Default::default()
        };
        let scissor = D3D11_RASTERIZER_DESC {
            CullMode: windows::Win32::Graphics::Direct3D11::D3D11_CULL_NONE,
            ScissorEnable: true.into(),
            ..culling
        };
        let (mut cull, mut clip) = (None, None);
        // SAFETY: Valid descriptors and out-slots.
        unsafe {
            device
                .CreateBlendState(&D3D11_BLEND_DESC::default(), Some(&mut no_writes))
                .expect("blend");
            device
                .CreateRasterizerState(&culling, Some(&mut cull))
                .expect("cull");
            device
                .CreateRasterizerState(&scissor, Some(&mut clip))
                .expect("scissor");
        }
        for (name, state) in [("cull", &cull), ("scissor", &clip)] {
            for (texture, same) in [(&equal, true), (&other, false)] {
                // SAFETY: Live states of this device.
                unsafe {
                    context.OMSetBlendState(no_writes.as_ref(), None, 0);
                    context.RSSetState(state.as_ref());
                    context.RSSetScissorRects(Some(&[RECT::default()]));
                }
                assert_eq!(
                    pixels.same_within(&context, texture, region, LONG),
                    same,
                    "{name}"
                );
            }
        }
    }
}

#[test]
fn nothing_stays_bound_after_a_comparison() {
    for (device, context) in devices() {
        let texture = image(&device, BGRA, 8, 8, &[7; 256]);
        let region = rect(0, 0, 8, 8);
        let mut pixels = SamePixels::new(&device).expect("new");
        pixels.keep(&context, &texture, region);
        assert!(pixels.same_within(&context, &texture, region, LONG));
        let (mut views, mut targets, mut blend) = ([None, None], [None], None);
        let mut mask = 0;
        // SAFETY: Valid out-slots for two views, one target and the blend state.
        unsafe {
            context.PSGetShaderResources(0, Some(&mut views));
            context.OMGetRenderTargets(Some(&mut targets), None);
            context.OMGetBlendState(Some(&mut blend), None, Some(&mut mask));
        }
        assert!(views.iter().all(Option::is_none));
        assert!(targets.iter().all(Option::is_none));
        assert!(blend.is_none() && mask == u32::MAX);
    }
}
