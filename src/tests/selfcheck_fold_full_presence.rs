//! GPU readback checks: at presence 1 a fold fades exactly as without liquid values.

use super::*;
use crate::d3d::D3dContext;
use crate::liquid::LiquidParams;
use crate::look::{GlassPreset, LookParams};
use crate::surface::{GlassPattern, SurfaceRelief};
use crate::types::TextureRegion;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE, D3D11_SUBRESOURCE_DATA,
    D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT, ID3D11Texture2D,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};

const SIZE: u32 = 256;

const DEPTH: &str = "float depth = max(product, min(surface.z, 0.55));";
const FACTOR: &str = "fold *= smoothstep(0.0, 1.0, max(2.25 * product, presence));";
/// The fold as on a pane without liquid values: the relief at its own depth, no factor.
const PLAIN: [(&str, &str); 2] = [(DEPTH, "float depth = surface.z;"), (FACTOR, "")];
/// What the shader read before: a floor of 0.55 at every depth.
const FLOORED: [(&str, &str); 2] = [
    (DEPTH, "float depth = max(product, 0.55);"),
    (FACTOR, "fold *= smoothstep(0.0, 1.0, 2.25 * product);"),
];

type Paint = fn(u32, u32) -> u8;

fn black(_: u32, _: u32) -> u8 {
    0
}

fn grey(x: u32, _: u32) -> u8 {
    x as u8
}

fn detailed(x: u32, y: u32) -> u8 {
    (x * 37 + y * 91) as u8
}

fn white(_: u32, _: u32) -> u8 {
    255
}

struct Rig {
    ctx: D3dContext,
    pipeline: GlassPipeline,
}

impl Rig {
    fn new() -> Self {
        let ctx = D3dContext::new().expect("D3D11 device");
        let pipeline = GlassPipeline::new(&ctx.device).expect("pipeline");
        Self { ctx, pipeline }
    }

    fn replacing(lines: &[(&str, &str)]) -> Self {
        let mut source = VITRUM_GLASS_PS_HLSL.to_string();
        for (line, without) in lines {
            assert!(source.contains(line), "moved: {line}");
            source = source.replace(line, without);
        }
        let mut rig = Self::new();
        rig.pipeline.ps =
            create_pixel_shader(&rig.ctx.device, &source, "ps_glass").expect("control");
        rig
    }

    fn texture(&self, bind: u32, paint: Option<Paint>) -> ID3D11Texture2D {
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
            BindFlags: bind,
            CPUAccessFlags: 0,
            MiscFlags: 0,
        };
        let data: Vec<u8> = paint.map_or_else(Vec::new, |f| {
            (0..SIZE * SIZE)
                .flat_map(|i| {
                    let v = f(i % SIZE, i / SIZE);
                    [v, v, v, 255]
                })
                .collect()
        });
        let init = D3D11_SUBRESOURCE_DATA {
            pSysMem: data.as_ptr().cast(),
            SysMemPitch: SIZE * 4,
            SysMemSlicePitch: 0,
        };
        let mut texture = None;
        // SAFETY: `data` holds SIZE x SIZE BGRA texels and lives through the call.
        unsafe {
            self.ctx
                .device
                .CreateTexture2D(&desc, paint.map(|_| &raw const init), Some(&mut texture))
                .expect("texture");
        }
        texture.expect("texture")
    }

    fn source(&self, paint: Paint) -> ID3D11ShaderResourceView {
        let texture = self.texture(D3D11_BIND_SHADER_RESOURCE.0 as u32, Some(paint));
        let mut view = None;
        // SAFETY: the texture has the shader-resource flag.
        unsafe {
            self.ctx
                .device
                .CreateShaderResourceView(&texture, None, Some(&mut view))
                .expect("view");
        }
        view.expect("view")
    }

    /// BGRA pixels of a pane over `sharp`, with a white blurred image.
    fn render(
        &self,
        sharp: Paint,
        look: ResolvedLook,
        surface: [f32; 4],
        presence: f32,
    ) -> Vec<u8> {
        let target = self.texture(D3D11_BIND_RENDER_TARGET.0 as u32, None);
        let mut rtv = None;
        // SAFETY: the texture has the render-target flag.
        unsafe {
            self.ctx
                .device
                .CreateRenderTargetView(&target, None, Some(&mut rtv))
                .expect("target view");
        }
        let constants = GlassConstants::build(
            (SIZE, SIZE),
            [0.0, 0.0, 1.0, 1.0],
            ResolvedShape {
                center: [128.0, 128.0],
                half_size: [110.0, 110.0],
                corner_radius: 20.0,
                squircle_power: 2.0,
                bevel_width: 14.0,
            },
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
        .with_surface(surface)
        .with_liquid(
            LiquidParams {
                presence,
                ..LiquidParams::default()
            }
            .to_gpu(0),
        );
        self.pipeline
            .draw(
                &self.ctx.context,
                &rtv.expect("target view"),
                &self.source(sharp),
                &self.source(white),
                (SIZE, SIZE),
                &constants,
            )
            .expect("draw");
        self.ctx
            .readback_region_bgra(
                &target,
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

fn folding() -> impl Iterator<Item = GlassPattern> {
    GlassPattern::ALL
        .into_iter()
        .filter(|&p| p != GlassPattern::Smooth)
}

fn surface(pattern: GlassPattern, scale: f32, depth: f32, angle: f32) -> [f32; 4] {
    SurfaceRelief::new(pattern, scale, depth, angle).to_gpu()
}

/// Nothing but the blur: a black sharp pixel over a white blurred image reads its weight.
fn weight_look(frost: f32) -> ResolvedLook {
    ResolvedLook {
        frost,
        tint_alpha: 0.0,
        refraction: 0.0,
        dispersion: 0.0,
        saturation: 1.0,
        rim_light: 0.0,
        grain: 0.0,
        ..LookParams::from_preset(GlassPreset::Liquid).resolve(0.5)
    }
}

fn worst(a: &[u8], b: &[u8]) -> u8 {
    assert_eq!(a.len(), b.len());
    a.iter()
        .zip(b)
        .map(|(a, b)| a.abs_diff(*b))
        .max()
        .expect("pixels")
}

#[test]
fn full_presence_folds_as_without_liquid_values() {
    let (new, plain) = (Rig::new(), Rig::replacing(&PLAIN));
    let look = weight_look(0.0101);
    let mut wrong = Vec::new();
    let mut folded = 0;
    for pattern in folding() {
        for (scale, angle) in [(4.0, 0.0), (14.0, 17.0), (48.0, 90.0), (400.0, -135.0)] {
            for depth in [0.05, 0.2, 0.4, 0.444, 0.445, 0.5, 0.549, 0.55, 0.7, 1.0] {
                let s = surface(pattern, scale, depth, angle);
                let want = plain.render(black, look, s, 1.0);
                folded += usize::from(want.chunks(4).any(|p| p[0] > 200));
                let off = worst(&new.render(black, look, s, 1.0), &want);
                if off > 0 {
                    wrong.push(format!("{pattern:?} {scale} {depth}: {off}"));
                }
            }
        }
    }
    assert!(folded > 50, "too few cases fold: {folded}");
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn presets_at_full_presence_fold_as_without_liquid_values() {
    let (new, plain) = (Rig::new(), Rig::replacing(&PLAIN));
    let mut shallow = 0;
    for preset in GlassPreset::ALL {
        let params = LookParams::from_preset(preset);
        shallow += usize::from(
            params.surface.pattern != GlassPattern::Smooth && params.surface.depth < 0.55,
        );
        let (look, s) = (params.resolve(0.5), params.surface.to_gpu());
        for paint in [black, grey, detailed] {
            let off = worst(
                &new.render(paint, look, s, 1.0),
                &plain.render(paint, look, s, 1.0),
            );
            assert_eq!(off, 0, "{preset:?}");
        }
    }
    assert!(shallow > 0);
}

#[test]
fn from_the_reference_depth_up_the_picture_is_unchanged() {
    let (new, old) = (Rig::new(), Rig::replacing(&FLOORED));
    let looks = [
        GlassPreset::Liquid,
        GlassPreset::Frosted,
        GlassPreset::Crystal,
    ]
    .map(|p| LookParams::from_preset(p).resolve(0.5));
    for (n, pattern) in folding().enumerate() {
        for scale in [14.0, 48.0] {
            for depth in [0.55, 0.5501, 0.7, 1.0] {
                for (i, presence) in [0.005, 0.2, 0.44, 0.56, 0.8, 1.0].into_iter().enumerate() {
                    let s = surface(pattern, scale, depth, 17.0);
                    let look = looks[(n + i) % 3];
                    assert!(
                        new.render(detailed, look, s, presence)
                            == old.render(detailed, look, s, presence),
                        "{pattern:?} {scale} {depth} {presence}"
                    );
                }
            }
        }
    }
}

/// From the reference up only depth * presence counts.
#[test]
fn equal_products_from_the_reference_up_give_the_same_picture() {
    let rig = Rig::new();
    let base = ResolvedLook {
        frost: 0.6,
        refraction: 0.8,
        ..weight_look(0.6)
    };
    for pattern in folding() {
        // Depth 1 under presence m against depth m under presence 1, and one more pair.
        for (z, m) in [(1.0, 0.56), (1.0, 0.66), (0.9, 0.8)] {
            let by_hand = ResolvedLook {
                frost: base.frost * m,
                refraction: base.refraction * m,
                ..base
            };
            for paint in [black, grey] {
                let off = worst(
                    &rig.render(paint, base, surface(pattern, 48.0, z, 17.0), m),
                    &rig.render(paint, by_hand, surface(pattern, 48.0, z * m, 17.0), 1.0),
                );
                assert!(off <= 1, "{pattern:?} {z} {m}: {off}");
            }
        }
    }
}

#[test]
fn below_the_reference_the_fold_fades_with_presence_only() {
    let rig = Rig::new();
    let look = weight_look(0.0101);
    let mut folded = 0;
    for pattern in folding() {
        for scale in [14.0, 48.0, 400.0] {
            for z in [0.2_f32, 0.4, 0.444, 0.5, 0.549] {
                let s = surface(pattern, scale, z, 17.0);
                // Right by `full_presence_folds_as_without_liquid_values`.
                let full = rig.render(black, look, s, 1.0);
                folded += usize::from(full.chunks(4).any(|p| p[0] > 200));
                for m in [0.01_f32, 0.2, 0.5, 0.8, 0.9, 0.99] {
                    let x = (m * (2.25 * z).max(1.0)).clamp(0.0, 1.0);
                    let factor = x * x * (3.0 - 2.0 * x);
                    let want: Vec<u8> = full
                        .iter()
                        .enumerate()
                        .map(|(i, &v)| match i % 4 {
                            3 => v,
                            _ => (f32::from(v) * factor).round() as u8,
                        })
                        .collect();
                    // The frost's own blur is under 1/255, so it shows as at most 1.
                    let off = worst(&rig.render(black, look, s, m), &want);
                    assert!(off <= 2, "{pattern:?} {scale} {z} {m}: {off}");
                }
            }
        }
    }
    assert!(folded > 30, "too few cases fold: {folded}");
}

/// No jump, no pixel that rises as presence falls, and nothing left near 0.
#[test]
fn the_fold_falls_once_and_smoothly_to_nothing() {
    let rig = Rig::new();
    let look = weight_look(0.0101);
    // Few cases: each takes 200 draws.
    for pattern in [
        GlassPattern::Fluted,
        GlassPattern::Prismatic,
        GlassPattern::Diamond,
        GlassPattern::Hammered,
    ] {
        for depth in [0.2, 0.4, 0.549, 1.0] {
            let s = surface(pattern, 48.0, depth, 17.0);
            let mut last = rig.render(black, look, s, 1.0);
            for step in (1..200).rev() {
                let presence = step as f32 / 200.0;
                let next = rig.render(black, look, s, presence);
                let at = format!("{pattern:?} {depth} {presence}");
                assert!(worst(&last, &next) <= 10, "jump: {at}");
                assert!(next.iter().zip(&last).all(|(n, l)| n <= l), "rises: {at}");
                last = next;
            }
            let left = last.chunks(4).map(|p| p[0]).max().expect("pixels");
            assert!(left <= 1, "{pattern:?} {depth}: {left}");
        }
    }
}

/// The fold block of the shader as it was before liquid values existed (a9c6b33).
const BEFORE_LIQUID: &str = "s = relief_slope(p);
        relief = s * surface.z * min(surface.y * 0.5, 24.0);
        fold = smoothstep(0.8, 1.8, max(length(ddx(relief)), length(ddy(relief))));";

/// Every line from the slope to the factor gives way to the old block.
fn before_liquid() -> Rig {
    let from = VITRUM_GLASS_PS_HLSL
        .find("s = relief_slope(p);")
        .expect("block start");
    let to = VITRUM_GLASS_PS_HLSL.find(FACTOR).expect("block end") + FACTOR.len();
    Rig::replacing(&[(&VITRUM_GLASS_PS_HLSL[from..to], BEFORE_LIQUID)])
}

#[test]
fn attack_full_presence_is_the_picture_from_before_liquid_values() {
    let (new, old) = (Rig::new(), before_liquid());
    let looks = [
        GlassPreset::Liquid,
        GlassPreset::Diamond,
        GlassPreset::Crystal,
    ]
    .map(|p| LookParams::from_preset(p).resolve(0.5));
    let depths = [
        1e-45, 1e-39, 1.2e-38, 1e-20, 1e-6, 0.01, 0.3, 0.4445, 0.5499999, 0.55, 0.5500001, 1.0,
    ];
    let mut wrong = Vec::new();
    let mut cases = 0;
    for pattern in GlassPattern::ALL {
        for (n, depth) in depths.into_iter().enumerate() {
            let scale = [4.0, 13.0, 48.0, 399.0][cases % 4];
            let s = surface(pattern, scale, depth, 61.0);
            // A presence over 1 is full presence too.
            let presence = [1.0, 7.0][n % 2];
            let off = worst(
                &new.render(detailed, looks[n % 3], s, presence),
                &old.render(detailed, looks[n % 3], s, 1.0),
            );
            if off > 0 {
                wrong.push(format!("{pattern:?} {scale} {depth:e}: {off}"));
            }
            cases += 1;
        }
    }
    assert_eq!(cases, GlassPattern::ALL.len() * 12);
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Two panes of the reference depth or more match when their products do, also where the
/// product itself is under the reference.
#[test]
fn attack_only_the_product_counts_between_deep_panes() {
    let rig = Rig::new();
    let mut cases = 0;
    let mut folded = 0;
    for pattern in folding() {
        for product in [0.05_f32, 0.2, 0.4, 0.444, 0.5, 0.549, 0.551] {
            let draw = |depth: f32| {
                let m = product / depth;
                // Dividing keeps the frost of the pane the same.
                let look = weight_look(0.0101 / m);
                rig.render(black, look, surface(pattern, 48.0, depth, 17.0), m)
            };
            let first = draw(0.6);
            folded += usize::from(first.chunks(4).any(|p| p[0] > 100));
            for depth in [0.8, 1.0] {
                let off = worst(&first, &draw(depth));
                assert!(off <= 1, "{pattern:?} {product} {depth}: {off}");
                cases += 1;
            }
        }
    }
    assert_eq!(cases, 140);
    assert!(folded > 15, "too few cases fold: {folded}");
}

/// The floor ends at the reference depth and the factor changes side near 0.444:
/// neither may show as a jump between two depths.
#[test]
fn attack_no_jump_from_one_depth_to_the_next() {
    let rig = Rig::new();
    let look = weight_look(0.0101);
    for pattern in [
        GlassPattern::Fluted,
        GlassPattern::Diamond,
        GlassPattern::Rain,
    ] {
        for presence in [0.4, 0.8, 0.99] {
            let at = |step: u16| {
                let depth = f32::from(step) / 1000.0;
                rig.render(black, look, surface(pattern, 48.0, depth, 17.0), presence)
            };
            let mut last = at(420);
            for step in 421..=580 {
                let next = at(step);
                let jump = worst(&last, &next);
                assert!(jump <= 10, "{pattern:?} {presence} {step}: {jump}");
                last = next;
            }
        }
    }
}

/// A product that the GPU flushes to 0 must give flat glass, not 0 / 0.
#[test]
fn attack_a_vanishing_product_shows_no_fold() {
    let rig = Rig::new();
    let look = weight_look(0.0101);
    let tiny = [1e-45_f32, 1e-39, 1.2e-38, 1e-30, 1e-20, 1e-7];
    let mut cases = 0;
    for pattern in folding() {
        for small in tiny {
            for (depth, presence) in [(small, small), (small, 0.5), (0.4, small), (1.0, small)] {
                let image = rig.render(black, look, surface(pattern, 14.0, depth, 17.0), presence);
                let largest = image.chunks(4).map(|p| p[0]).max().expect("pixels");
                assert!(
                    largest <= 1,
                    "{pattern:?} {depth:e} {presence:e}: {largest}"
                );
                cases += 1;
            }
        }
    }
    assert_eq!(cases, 240);
}
