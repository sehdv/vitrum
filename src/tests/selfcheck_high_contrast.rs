//! The high-contrast outline: what a renderer is asked to draw, and what that looks like.

use super::tests::settings;
use super::*;
use crate::contrast::wcag_contrast_ratio;
use crate::d3d::D3dContext;
use crate::glass_shader::{GlassConstants, GlassPipeline};
use crate::shape::{DropShadow, GlassShape};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE, D3D11_CPU_ACCESS_READ, D3D11_MAP_READ,
    D3D11_MAPPED_SUBRESOURCE, D3D11_SUBRESOURCE_DATA, D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT,
    D3D11_USAGE_STAGING, ID3D11Texture2D,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};

const TEXTS: [[f32; 3]; 4] = [[1.0; 3], [0.0; 3], [1.0, 1.0, 0.0], [f32::NAN, 7.0, -1.0]];

fn looks(follow: bool, high_contrast: bool, transparency: bool, text_rgb: [f32; 3]) -> Looks {
    let base = settings();
    Looks {
        follow,
        text_rgb,
        prefs: SystemGlassPrefs {
            high_contrast,
            transparency_enabled: transparency,
            ..base.prefs
        },
        ..base
    }
}

#[test]
fn only_a_followed_high_contrast_setting_gives_an_outline() {
    let scales = [1.0, 1.25, 1.5, 2.0, 6.0, 0.0, -1.0, f32::NAN, f32::INFINITY];
    for bits in 0..8 {
        let (follow, hc, transparency) = (bits & 1 != 0, bits & 2 != 0, bits & 4 != 0);
        for text in TEXTS {
            for scale in scales {
                let got = looks(follow, hc, transparency, text).outline(scale);
                let want = if follow && hc {
                    GlassOutline::new(text, 2.0 * scale)
                } else {
                    GlassOutline::default()
                };
                assert_eq!(got, want, "{follow} {hc} {transparency} {text:?} {scale}");
            }
        }
    }
}

#[test]
fn an_outline_follows_every_change_and_new_settings_keep_the_text_colour() {
    let mut now = looks(true, false, true, [1.0; 3]);
    assert_eq!(now.outline(1.0), GlassOutline::default());
    let off = now.prefs;
    let on = SystemGlassPrefs {
        high_contrast: true,
        ..off
    };
    assert!(now.refresh(on, now.window_rgb));
    let first = now.outline(1.0);
    assert_eq!(first, GlassOutline::new([1.0; 3], 2.0));
    assert_ne!(now.outline(1.5), first, "scale");
    now.text_rgb = [1.0, 1.0, 0.0];
    assert_ne!(now.outline(1.0), first, "text colour");
    now.follow = false;
    assert_eq!(now.outline(1.0), GlassOutline::default(), "opted out");
    now.follow = true;
    assert!(now.refresh(off, [0.0; 3]));
    assert_eq!(now.outline(1.0), GlassOutline::default(), "switched off");
    assert_eq!(now.text_rgb, [1.0, 1.0, 0.0]);
}

const SIZE: u32 = 64;

fn texture(ctx: &D3dContext, bind: u32, pixels: Option<&[u8]>) -> ID3D11Texture2D {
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
        Usage: if bind == 0 {
            D3D11_USAGE_STAGING
        } else {
            D3D11_USAGE_DEFAULT
        },
        BindFlags: bind,
        CPUAccessFlags: if bind == 0 {
            D3D11_CPU_ACCESS_READ.0 as u32
        } else {
            0
        },
        MiscFlags: 0,
    };
    let init = pixels.map(|p| D3D11_SUBRESOURCE_DATA {
        pSysMem: p.as_ptr().cast(),
        SysMemPitch: SIZE * 4,
        SysMemSlicePitch: 0,
    });
    let mut tex = None;
    // SAFETY: `pixels`, when given, holds SIZE x SIZE BGRA texels.
    unsafe {
        ctx.device
            .CreateTexture2D(&desc, init.as_ref().map(std::ptr::from_ref), Some(&mut tex))
    }
    .expect("texture");
    tex.expect("texture")
}

/// The middle row, as RGB, of a pane of `fill` covering the whole target.
fn middle_row(
    ctx: &D3dContext,
    pipeline: &mut GlassPipeline,
    preset: GlassPreset,
    fill: [f32; 3],
    outline: GlassOutline,
) -> Vec<[f32; 3]> {
    let [r, g, b] = fill.map(|c| (c * 255.0).round() as u8);
    let backdrop = [b, g, r, 255].repeat((SIZE * SIZE) as usize);
    let src = texture(ctx, D3D11_BIND_SHADER_RESOURCE.0 as u32, Some(&backdrop));
    let dst = texture(ctx, D3D11_BIND_RENDER_TARGET.0 as u32, None);
    let staging = texture(ctx, 0, None);
    let (mut srv, mut rtv) = (None, None);
    // SAFETY: each texture has the flag its view needs.
    unsafe {
        ctx.device
            .CreateShaderResourceView(&src, None, Some(&mut srv))
            .expect("view");
        ctx.device
            .CreateRenderTargetView(&dst, None, Some(&mut rtv))
            .expect("target view");
    }
    let (srv, rtv) = (srv.expect("view"), rtv.expect("target view"));

    let params = effective_look_for_prefs(
        LookParams::from_preset(preset),
        looks(true, true, true, fill).prefs,
    );
    let mut look = params.resolve(0.5);
    look.tint_rgb = fill;
    let shape = GlassShape::RoundedRect {
        x: 0.0,
        y: 0.0,
        width: SIZE as f32,
        height: SIZE as f32,
        corner_radius_px: 8.0,
        corner_style: crate::shape::CornerStyle::Circular,
    }
    .resolve(SIZE, SIZE);
    let constants = GlassConstants::build(
        (SIZE, SIZE),
        [0.0, 0.0, 1.0, 1.0],
        shape,
        DropShadow {
            opacity: 0.0,
            blur_px: 0.0,
            offset_y_px: 0.0,
        },
        look,
        Default::default(),
        0,
        None,
        0.0,
        0.0,
    )
    .with_surface(params.surface.to_gpu())
    .with_liquid(LiquidParams::default().to_gpu(0));
    pipeline.set_outline(outline);
    pipeline
        .draw(&ctx.context, &rtv, &srv, &srv, (SIZE, SIZE), &constants)
        .expect("draw");

    let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
    // SAFETY: `staging` is a CPU-readable texture of the same size and format as `dst`.
    unsafe {
        ctx.context.CopyResource(&staging, &dst);
        ctx.context
            .Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))
            .expect("map");
    }
    let start = (SIZE / 2) as usize * mapped.RowPitch as usize;
    // SAFETY: the mapping holds SIZE rows of `RowPitch` bytes until `Unmap`.
    let row = unsafe {
        std::slice::from_raw_parts(mapped.pData.cast::<u8>().add(start), SIZE as usize * 4)
    };
    let row = row
        .as_chunks::<4>()
        .0
        .iter()
        // The soft pixel at the pane's rim is premultiplied; take the colour out of it.
        .map(|p| [p[2], p[1], p[0]].map(|c| f32::from(c) / f32::from(p[3].max(1))))
        .collect();
    // SAFETY: mapped above, and no reference into it is left.
    unsafe { ctx.context.Unmap(&staging, 0) };
    row
}

fn near(got: [f32; 3], want: [f32; 3]) -> bool {
    got.iter()
        .zip(want)
        .all(|(g, w)| (g - w).abs() <= 1.5 / 255.0)
}

#[test]
fn the_drawn_edge_contrasts_with_the_fill_as_the_system_colours_do() {
    let ctx = D3dContext::new().expect("D3D11 device");
    let mut pipeline = GlassPipeline::new(&ctx.device).expect("pipeline");
    let navy = [0.0, 0.0, 0.5];
    for (window, text) in [
        ([0.0; 3], [1.0; 3]),
        ([1.0; 3], [0.0; 3]),
        ([0.0; 3], [1.0, 1.0, 0.0]),
        (navy, [1.0; 3]),
    ] {
        for scale in [1.0, 1.25, 1.5, 2.0, 3.0] {
            let name = format!("{window:?} {text:?} {scale}");
            let outline = looks(true, true, true, text).outline(scale);
            let row = middle_row(&ctx, &mut pipeline, GlassPreset::Liquid, window, outline);
            let width = 2.0 * scale;
            let full = width.floor() as usize;
            for x in (0..full).chain(SIZE as usize - full..SIZE as usize) {
                assert!(near(row[x], text), "{name} x {x}: {:?}", row[x]);
            }
            // Inside the line and its soft pixel, clear of the bevel: the fill.
            let mid = row[SIZE as usize / 2];
            assert!(near(mid, window), "{name}: {mid:?}");
            assert!(!near(row[width.ceil() as usize + 1], text), "{name}");
            let want = wcag_contrast_ratio(text, window);
            assert!(wcag_contrast_ratio(row[0], mid) >= want * 0.98, "{name}");
        }
        let none = looks(true, false, false, text).outline(2.0);
        let plain = middle_row(&ctx, &mut pipeline, GlassPreset::Liquid, window, none);
        assert!(!near(plain[0], text), "{window:?}: {:?}", plain[0]);
    }
}

/// Whatever the app's look and the system's colours, the line is drawn in the text
/// colour, on both sides and as wide as the scale asks, around the window colour.
#[test]
fn every_preset_and_colour_pair_draws_its_own_line() {
    let colours = [
        [0u8, 0, 0],
        [255, 255, 255],
        [255, 255, 0],
        [0, 0, 128],
        [128, 128, 128],
        [1, 2, 3],
        [254, 253, 252],
    ]
    .map(|c| c.map(|v| f32::from(v) / 255.0));
    let scales = [0.5, 1.0, 1.25, 1.75, 2.5, 6.0];
    let ctx = D3dContext::new().expect("D3D11 device");
    let mut pipeline = GlassPipeline::new(&ctx.device).expect("pipeline");
    let mut drawn = 0;
    for (p, preset) in GlassPreset::ALL.into_iter().enumerate() {
        for (w, window) in colours.into_iter().enumerate() {
            for (t, text) in colours.into_iter().enumerate() {
                let scale = scales[(p + w + t) % scales.len()];
                let name = format!("{preset:?} {window:?} {text:?} {scale}");
                let outline = looks(true, true, true, text).outline(scale);
                let row = middle_row(&ctx, &mut pipeline, preset, window, outline);
                let full = (2.0 * scale).floor() as usize;
                for x in (0..full).chain(SIZE as usize - full..SIZE as usize) {
                    assert!(near(row[x], text), "{name} x {x}: {:?}", row[x]);
                }
                let mid = row[SIZE as usize / 2];
                assert!(near(mid, window), "{name}: {mid:?}");
                drawn += 1;
            }
        }
    }
    assert_eq!(drawn, GlassPreset::ALL.len() * 49);
}
