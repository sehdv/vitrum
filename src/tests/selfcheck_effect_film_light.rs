//! The thin film shows on every backdrop: it blends the colour towards its own colours.

use super::*;
use crate::d3d::D3dContext;
use crate::effects::GlassEffects;
use crate::look::ResolvedLook;
use crate::types::TextureRegion;
use std::f32::consts::TAU;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE, D3D11_SUBRESOURCE_DATA,
    D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};

const SIZE: u32 = 256;
const BEVEL: f32 = 32.0;
const PANE: ResolvedShape = ResolvedShape {
    center: [128.0, 128.0],
    half_size: [112.0, 112.0],
    corner_radius: 40.0,
    squircle_power: 2.0,
    bevel_width: BEVEL,
};

/// Untinted, sharp, unlit glass: the pane shows the backdrop as it is.
const NEUTRAL: ResolvedLook = ResolvedLook {
    frost: 0.0,
    tint_rgb: [0.0; 3],
    tint_alpha: 0.0,
    refraction: 0.0,
    dispersion: 0.0,
    saturation: 1.0,
    rim_light: 0.0,
    grain: 0.0,
    light_weight: 0.0,
    blur_passes: 0,
    blur_offset: 0.5,
};

/// `[strength, nm, variation, phase]` of the pearl preset.
const PEARL: [f32; 4] = [
    GlassEffects::PEARL.film,
    GlassEffects::PEARL.film_nm,
    GlassEffects::PEARL.film_variation,
    0.0,
];

struct Gpu {
    ctx: D3dContext,
    pipeline: GlassPipeline,
}

impl Gpu {
    fn new() -> Self {
        let ctx = D3dContext::new().expect("D3D11 device");
        let pipeline = GlassPipeline::new(&ctx.device).expect("pipeline");
        Self { ctx, pipeline }
    }

    /// The pane over a backdrop of `[b, g, r]` texels; BGRA.
    fn draw(
        &self,
        texel: impl Fn(u32, u32) -> [u8; 3],
        look: ResolvedLook,
        presence: f32,
        film: [f32; 4],
    ) -> Vec<u8> {
        self.draw_lit(texel, look, presence, film, 0.0)
    }

    /// `draw` with water light of strength `light` under the film.
    fn draw_lit(
        &self,
        texel: impl Fn(u32, u32) -> [u8; 3],
        look: ResolvedLook,
        presence: f32,
        film: [f32; 4],
        light: f32,
    ) -> Vec<u8> {
        let pixels: Vec<u8> = (0..SIZE * SIZE)
            .flat_map(|i| {
                let [b, g, r] = texel(i % SIZE, i / SIZE);
                [b, g, r, 255]
            })
            .collect();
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
            BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
            CPUAccessFlags: 0,
            MiscFlags: 0,
        };
        let out_desc = D3D11_TEXTURE2D_DESC {
            BindFlags: D3D11_BIND_RENDER_TARGET.0 as u32,
            ..desc
        };
        let init = D3D11_SUBRESOURCE_DATA {
            pSysMem: pixels.as_ptr().cast(),
            SysMemPitch: SIZE * 4,
            SysMemSlicePitch: 0,
        };
        let (mut src, mut srv, mut dst, mut rtv) = (None, None, None, None);
        let device = &self.ctx.device;
        // SAFETY: `pixels` holds SIZE * SIZE BGRA texels and each view matches the bind flag.
        unsafe {
            device
                .CreateTexture2D(&desc, Some(&init), Some(&mut src))
                .expect("source");
            device
                .CreateShaderResourceView(src.as_ref().expect("source"), None, Some(&mut srv))
                .expect("source view");
            device
                .CreateTexture2D(&out_desc, None, Some(&mut dst))
                .expect("target");
            device
                .CreateRenderTargetView(dst.as_ref().expect("target"), None, Some(&mut rtv))
                .expect("target view");
        }
        let srv = srv.expect("source view");
        let constants = GlassConstants::build(
            (SIZE, SIZE),
            [0.0, 0.0, 1.0, 1.0],
            PANE,
            DropShadow {
                opacity: 0.0,
                blur_px: 12.0,
                offset_y_px: 4.0,
            },
            look,
            [GpuLens::default(); MAX_LENSES],
            0,
            None,
            0.0,
            0.0,
        )
        .with_liquid(GpuLiquid {
            params: [0.0, 0.0, 4.0, presence],
            ..GpuLiquid::default()
        });
        let effects = GpuEffects {
            film,
            light: [light, 140.0, 0.0, 0.0],
        };
        self.pipeline
            .set_effects(&self.ctx.context, &effects)
            .expect("set");
        self.pipeline
            .draw(
                &self.ctx.context,
                &rtv.expect("target view"),
                &srv,
                &srv,
                (SIZE, SIZE),
                &constants,
            )
            .expect("draw");
        self.ctx
            .readback_region_bgra(
                &dst.expect("target"),
                TextureRegion {
                    x: 0,
                    y: 0,
                    width: SIZE,
                    height: SIZE,
                },
            )
            .expect("readback")
    }
}

/// Every pixel well inside the pane, as `(byte offset, position, edge_t)`.
fn inside() -> impl Iterator<Item = (usize, [f32; 2], f32)> {
    (0..SIZE * SIZE).filter_map(|i| {
        let p = [i % SIZE, i / SIZE].map(|v| v as f32 + 0.5 - 128.0);
        let q = p.map(|v| v.abs() - (112.0 - 40.0));
        let d = q[0].max(0.0).hypot(q[1].max(0.0)) + q[0].max(q[1]).min(0.0) - 40.0;
        (d < -0.8).then_some((i as usize * 4, p, (1.0 + d / BEVEL).clamp(0.0, 1.0)))
    })
}

/// For `[b, g, r]`: how far the film blends, and the colour it blends towards.
fn film_at(film: [f32; 4], p: [f32; 2], edge: f32) -> (f32, [f32; 3]) {
    let [strength, nm, variation, phase] = film;
    let wave = [
        (110.0, 20.0, 1.0),
        (170.0, 140.0, -2.0),
        (250.0, 260.0, 3.0),
    ]
    .map(|(length, degrees, turns): (f32, f32, f32)| {
        let (sin, cos) = degrees.to_radians().sin_cos();
        (TAU / length * (p[0] * cos + p[1] * sin) + turns * phase).sin()
    })
    .iter()
    .sum::<f32>()
        / 3.0;
    let sin_t = 0.9 * edge / 1.33;
    let path = TAU * 1.33 * nm * (1.0 + variation * wave) * (1.0 - sin_t * sin_t).sqrt() / 2.0;
    let a = strength * (0.18 + 0.62 * edge * edge);
    let colour = [465.0, 532.0, 630.0].map(|lambda| (path * 2.0 / lambda).sin().powi(2));
    (0.75 * a, colour)
}

/// The widest gap between two channels anywhere in the flat middle.
fn spread(pixel: impl Fn(usize, [f32; 2]) -> [f32; 3]) -> f32 {
    inside()
        .filter(|&(_, _, edge)| edge == 0.0)
        .map(|(i, p, _)| {
            let c = pixel(i, p);
            c[0].max(c[1]).max(c[2]) - c[0].min(c[1]).min(c[2])
        })
        .fold(0.0, f32::max)
}

#[test]
fn every_grey_shows_the_colours_as_strongly_as_black_does() {
    let gpu = Gpu::new();
    // What the film showed on black before: a blend of `a * r * r` towards 0.75.
    let black = spread(|_, p| {
        let (k, colour) = film_at(PEARL, p, 0.0);
        colour.map(|v| k * v * 255.0)
    });
    assert!(black > 14.0 && black < 17.0, "{black}");
    for grey in 0..=255u8 {
        let got = gpu.draw(|_, _| [grey; 3], NEUTRAL, 1.0, PEARL);
        let shown = spread(|i, _| [0, 1, 2].map(|c| f32::from(got[i + c])));
        assert!(
            shown >= 12.0 && shown <= black + 1.0,
            "grey {grey}: spread {shown}, black {black}"
        );
    }
}

#[test]
fn every_backdrop_is_blended_towards_the_film_colours() {
    let gpu = Gpu::new();
    let tinted = ResolvedLook {
        tint_rgb: [0.9, 0.3, 0.1],
        tint_alpha: 0.6,
        saturation: 1.4,
        ..NEUTRAL
    };
    // Black, white, a black to white ramp, saturated bars and noise.
    let backdrops: [fn(u32, u32) -> [u8; 3]; 5] = [
        |_, _| [0; 3],
        |_, _| [255; 3],
        |x, _| [x as u8; 3],
        |x, _| [0, 1, 2].map(|c| if (x / 32) >> c & 1 == 1 { 255 } else { 0 }),
        |x, y| {
            let [b, g, r, _] = (y * SIZE + x).wrapping_mul(2_654_435_761).to_le_bytes();
            [b ^ r, g, r]
        },
    ];
    let films = [
        PEARL,
        [1.0, 420.0, 0.35, 1.3],
        [1.0, 80.0, 1.0, 5.9],
        [0.7, 1200.0, 1.0, 2.2],
    ];
    for (n, backdrop) in backdrops.into_iter().enumerate() {
        for (look, presence) in [(NEUTRAL, 1.0), (tinted, 1.0), (NEUTRAL, 0.5)] {
            let base = gpu.draw(backdrop, look, presence, [0.0; 4]);
            for film in films {
                let got = gpu.draw(backdrop, look, presence, film);
                for (i, p, edge) in inside() {
                    let (k, colour) = film_at(film, p, edge);
                    for c in 0..3 {
                        let from = f32::from(base[i + c]);
                        let want = from + (colour[c] * 255.0 - from) * k * presence;
                        assert!(
                            (f32::from(got[i + c]) - want).abs() <= 1.5,
                            "backdrop {n} film {film:?} presence {presence} channel {c} at {p:?}: \
                             got {} want {want}",
                            got[i + c]
                        );
                    }
                    assert_eq!(got[i + 3], base[i + 3]);
                }
            }
        }
    }
}

#[test]
fn no_film_or_no_presence_changes_no_bit() {
    let gpu = Gpu::new();
    let ramp = |x: u32, y: u32| [x as u8, y as u8, 255 - x as u8];
    let lit = ResolvedLook {
        tint_rgb: [0.2, 0.5, 0.9],
        tint_alpha: 0.3,
        saturation: 1.8,
        rim_light: 1.0,
        grain: 0.05,
        ..NEUTRAL
    };
    for (presence, film) in [(1.0, [0.0, 900.0, 1.0, 2.0]), (0.0, [1.0, 900.0, 1.0, 2.0])] {
        let off = gpu.draw(ramp, lit, presence, [0.0; 4]);
        assert!(
            gpu.draw(ramp, lit, presence, film) == off,
            "{presence} {film:?}"
        );
    }
}

#[test]
fn greys_show_the_colours_at_every_phase() {
    let gpu = Gpu::new();
    let black = spread(|_, p| {
        let (k, colour) = film_at(PEARL, p, 0.0);
        colour.map(|v| k * v * 255.0)
    });
    let mut cases = 0;
    for step in 0..32 {
        let film = [PEARL[0], PEARL[1], PEARL[2], TAU * step as f32 / 32.0];
        for grey in [0, 1, 50, 64, 128, 191, 210, 254, 255u8] {
            let got = gpu.draw(|_, _| [grey; 3], NEUTRAL, 1.0, film);
            let shown = spread(|i, _| [0, 1, 2].map(|c| f32::from(got[i + c])));
            assert!(
                shown >= 12.0 && shown <= black + 1.0,
                "grey {grey} phase {}: spread {shown}, black {black}",
                film[3]
            );
            cases += 1;
        }
    }
    assert_eq!(cases, 288);
}

#[test]
fn the_film_blends_over_the_water_light() {
    let gpu = Gpu::new();
    let ramp = |x: u32, y: u32| [x as u8, y as u8, 255 - x as u8];
    for backdrop in [ramp, |_, _| [255; 3]] {
        for film in [PEARL, [1.0, 420.0, 1.0, 4.0]] {
            let base = gpu.draw_lit(backdrop, NEUTRAL, 1.0, [0.0, 0.0, 0.0, film[3]], 1.0);
            let got = gpu.draw_lit(backdrop, NEUTRAL, 1.0, film, 1.0);
            assert!(base != gpu.draw(backdrop, NEUTRAL, 1.0, [0.0; 4]));
            for (i, p, edge) in inside() {
                let (k, colour) = film_at(film, p, edge);
                for c in 0..3 {
                    let from = f32::from(base[i + c]);
                    let want = from + (colour[c] * 255.0 - from) * k;
                    assert!(
                        (f32::from(got[i + c]) - want).abs() <= 1.5,
                        "{film:?} channel {c} at {p:?}: got {} want {want}",
                        got[i + c]
                    );
                }
            }
        }
    }
}

#[test]
fn a_broken_strength_draws_no_film() {
    let gpu = Gpu::new();
    for grey in [0, 128, 255u8] {
        let off = gpu.draw(|_, _| [grey; 3], NEUTRAL, 1.0, [0.0; 4]);
        for strength in [-0.0, -1.0, f32::NEG_INFINITY, f32::NAN] {
            let got = gpu.draw(|_, _| [grey; 3], NEUTRAL, 1.0, [strength, 900.0, 1.0, 2.0]);
            assert!(got == off, "grey {grey} strength {strength}");
        }
    }
}
