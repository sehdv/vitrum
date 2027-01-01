//! GPU readback checks: the fold of the relief fades with depth * presence.

use super::*;
use crate::d3d::D3dContext;
use crate::liquid::{FrostFade, LiquidParams};
use crate::look::{GlassPreset, LookParams};
use crate::surface::{GlassPattern, SurfaceRelief};
use crate::types::TextureRegion;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE, D3D11_SUBRESOURCE_DATA,
    D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT, ID3D11Texture2D,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};

const SIZE: u32 = 256;
/// The reference depth and the factor, and what each is without this behaviour.
const LINES: [(&str, &str); 2] = [
    (
        "float depth = max(product, min(surface.z, 0.55));",
        "float depth = product;",
    ),
    (
        "fold *= smoothstep(0.0, 1.0, max(2.25 * product, presence));",
        "",
    ),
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

    /// The shader that reads the fold from the relief it draws, with no factor.
    fn plain() -> Self {
        Self::replacing(&LINES)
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
        let liquid = LiquidParams {
            presence,
            ..LiquidParams::default()
        };
        self.render_liquid(sharp, look, surface, liquid, None)
    }

    fn render_liquid(
        &self,
        sharp: Paint,
        look: ResolvedLook,
        surface: [f32; 4],
        liquid: LiquidParams,
        lens: Option<GpuLens>,
    ) -> Vec<u8> {
        let mut lenses = [GpuLens::default(); MAX_LENSES];
        lenses[0] = lens.unwrap_or_default();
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
            lenses,
            u32::from(lens.is_some()),
            None,
            0.0,
            0.0,
        )
        .with_surface(surface)
        .with_liquid(liquid.to_gpu(0));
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

#[test]
fn deep_presets_at_full_presence_keep_their_picture() {
    let (new, old) = (Rig::new(), Rig::plain());
    let mut checked = 0;
    for preset in GlassPreset::ALL {
        let params = LookParams::from_preset(preset);
        // Shallower ones read their fold from a deeper relief.
        if params.surface.pattern == GlassPattern::Smooth || params.surface.depth < 0.55 {
            continue;
        }
        checked += 1;
        let (look, surface) = (params.resolve(0.5), params.surface.to_gpu());
        for paint in [black, grey, detailed] {
            assert!(
                new.render(paint, look, surface, 1.0) == old.render(paint, look, surface, 1.0),
                "{preset:?}"
            );
        }
    }
    assert!(checked >= 7, "{checked}");
}

/// Black sharp, white blur and hardly any frost: a pixel is its fold weight.
/// The fixed frost passes 0.01 halfway, where the fold must not appear at once.
#[test]
fn the_fold_grows_without_a_jump() {
    let rig = Rig::new();
    let base = ResolvedLook {
        tint_alpha: 0.0,
        refraction: 0.0,
        dispersion: 0.0,
        saturation: 1.0,
        rim_light: 0.0,
        grain: 0.0,
        ..LookParams::from_preset(GlassPreset::Liquid).resolve(0.5)
    };
    for pattern in GlassPattern::ALL {
        if pattern == GlassPattern::Smooth {
            continue;
        }
        for (scale, fixed) in [(48.0, None), (14.0, None), (48.0, Some(0.02))] {
            // Turned, so creases cross the 2x2 quads that `ddx` reads.
            let surface = SurfaceRelief::new(pattern, scale, 1.0, 17.0).to_gpu();
            let mut last: Option<Vec<u8>> = None;
            let mut largest = 0;
            for step in 1..=200 {
                let presence = step as f32 / 200.0;
                // The shader scales the frost by presence: dividing keeps its
                // own blur next to nothing.
                let look = ResolvedLook {
                    frost: fixed.unwrap_or(0.0101 / presence),
                    ..base
                };
                let next = rig.render(black, look, surface, presence);
                if let Some(last) = last {
                    let worst = last.iter().zip(&next).map(|(a, b)| a.abs_diff(*b)).max();
                    largest = largest.max(worst.expect("pixels"));
                }
                last = Some(next);
            }
            println!("{pattern:?} {scale}: largest step {largest}");
            assert!(largest <= 10, "{pattern:?} {scale}: {largest}");
            // Creases still reach the full blur.
            let full = last.expect("drawn");
            if matches!(pattern, GlassPattern::Fluted | GlassPattern::Prismatic) {
                assert!(full.chunks(4).any(|p| p[0] >= 254), "{pattern:?} {scale}");
            }
        }
    }
}

/// Diamond at depth 0.4 keeps at least 0.8 of its fold.
#[test]
fn shallow_diamond_still_blurs_its_folds() {
    let look = ResolvedLook {
        frost: 0.0101,
        tint_alpha: 0.0,
        refraction: 0.0,
        dispersion: 0.0,
        saturation: 1.0,
        rim_light: 0.0,
        grain: 0.0,
        ..LookParams::from_preset(GlassPreset::Liquid).resolve(0.5)
    };
    let surface = SurfaceRelief::new(GlassPattern::Diamond, 32.0, 0.4, 0.0).to_gpu();
    let image = Rig::new().render(black, look, surface, 1.0);
    let largest = image.chunks(4).map(|p| p[0]).max().expect("pixels");
    assert!(largest >= 204, "{largest}");
}

fn folding() -> impl Iterator<Item = GlassPattern> {
    GlassPattern::ALL
        .into_iter()
        .filter(|&p| p != GlassPattern::Smooth)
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

fn surface(pattern: GlassPattern, scale: f32, depth: f32, angle: f32) -> [f32; 4] {
    SurfaceRelief::new(pattern, scale, depth, angle).to_gpu()
}

#[test]
fn attack_products_from_the_reference_up_are_untouched() {
    let (new, old) = (Rig::new(), Rig::plain());
    let looks = [
        GlassPreset::Liquid,
        GlassPreset::Frosted,
        GlassPreset::Crystal,
    ]
    .map(|p| LookParams::from_preset(p).resolve(0.5));
    let mut cases = 0;
    for (n, pattern) in folding().enumerate() {
        for scale in [4.0, 14.0, 48.0, 400.0] {
            for (depth, presence) in [
                (0.55, 1.0),
                (0.5501, 1.0),
                (1.0, 0.56),
                (0.7, 0.8),
                (1.0, 1.0),
            ] {
                let angle = [0.0, 17.0, 90.0, -135.0][cases % 4];
                let s = surface(pattern, scale, depth, angle);
                let look = looks[(n + cases) % 3];
                assert!(
                    new.render(detailed, look, s, presence)
                        == old.render(detailed, look, s, presence),
                    "{pattern:?} scale={scale} depth={depth} presence={presence} angle={angle}"
                );
                cases += 1;
            }
        }
    }
    assert_eq!(cases, 200);
}

/// From the reference depth up; shallower glass at full presence folds by its own depth.
#[test]
fn attack_only_the_product_counts() {
    let rig = Rig::new();
    let base = ResolvedLook {
        frost: 0.6,
        refraction: 0.8,
        ..weight_look(0.6)
    };
    let mut cases = 0;
    for pattern in folding() {
        for scale in [14.0, 48.0] {
            for (depth, presence) in [
                (1.0, 0.551),
                (1.0, 0.6),
                (0.9, 0.9),
                (0.8, 0.7),
                (0.7, 0.9),
                (0.6, 0.95),
                (0.56, 0.99),
            ] {
                let by_hand = ResolvedLook {
                    frost: base.frost * presence,
                    refraction: base.refraction * presence,
                    ..base
                };
                for paint in [black, grey] {
                    let faded =
                        rig.render(paint, base, surface(pattern, scale, depth, 17.0), presence);
                    let shallow = surface(pattern, scale, depth * presence, 17.0);
                    let off = worst(&faded, &rig.render(paint, by_hand, shallow, 1.0));
                    assert!(off <= 1, "{pattern:?} {scale} {depth} {presence}: {off}");
                    cases += 1;
                }
            }
        }
    }
    assert_eq!(cases, 280);
}

/// Under the reference depth the fold is the one at that depth, times the factor alone.
#[test]
fn attack_under_the_reference_the_fold_only_fades() {
    let rig = Rig::new();
    let look = weight_look(0.0101);
    let mut cases = 0;
    let mut folded = 0;
    for pattern in folding() {
        for scale in [14.0, 48.0, 400.0] {
            let at = |depth, presence| {
                rig.render(black, look, surface(pattern, scale, depth, 17.0), presence)
            };
            let reference = at(0.55, 1.0);
            folded += usize::from(reference.chunks(4).any(|p| p[0] > 200));
            for product in [0.01_f32, 0.1, 0.2, 0.3, 0.44, 0.5, 0.549] {
                let x = (2.25 * product).clamp(0.0, 1.0);
                let factor = x * x * (3.0 - 2.0 * x);
                let want: Vec<u8> = reference
                    .iter()
                    .enumerate()
                    .map(|(i, &v)| {
                        if i % 4 == 3 {
                            v
                        } else {
                            (f32::from(v) * factor).round() as u8
                        }
                    })
                    .collect();
                for (depth, presence) in [(0.55, product / 0.55), (1.0, product)] {
                    // The frost's own blur is under 1/255, so it shows as at most 1.
                    let off = worst(&at(depth, presence), &want);
                    assert!(off <= 2, "{pattern:?} {scale} {depth} {presence}: {off}");
                    cases += 1;
                }
            }
        }
    }
    assert_eq!(cases, 420);
    assert!(
        folded >= 15,
        "the reference folds in too few cases: {folded}"
    );
}

#[test]
fn attack_no_relief_never_folds() {
    let rig = Rig::new();
    let look = weight_look(0.0101);
    let mut surfaces = vec![
        surface(GlassPattern::Smooth, 48.0, 1.0, 0.0),
        [0.0, 24.0, 1.0, 0.0],
        [1.0, 24.0, 0.0, 0.0],
        [1.0, 24.0, f32::NAN, 0.0],
    ];
    surfaces.extend(folding().map(|p| surface(p, 14.0, 1e-6, 0.0)));
    for s in surfaces {
        for presence in [0.0, 1e-7, 0.5, 1.0] {
            let image = rig.render(black, look, s, presence);
            let largest = image.chunks(4).map(|p| p[0]).max().expect("pixels");
            assert!(largest <= 1, "{s:?} {presence}: {largest}");
        }
    }
}

/// Up to the frost with no blur passes nothing reads the blur; above it the
/// fold and the frost grow with presence, never at once.
#[test]
fn attack_the_frost_gate_over_presence() {
    let rig = Rig::new();
    let mut cases = 0;
    for pattern in [GlassPattern::Fluted, GlassPattern::Hammered] {
        let s = surface(pattern, 48.0, 1.0, 17.0);
        for frost in [0.0, 0.005, 0.01] {
            for presence in [0.01, 0.5, 1.0] {
                let image = rig.render(black, weight_look(frost), s, presence);
                assert!(
                    image.chunks(4).all(|p| p[0] == 0),
                    "{pattern:?} {frost} {presence}"
                );
                cases += 1;
            }
        }
        for frost in [0.0101, 0.015, 0.04, 0.1, 0.35, 1.0] {
            let mut last = rig.render(black, weight_look(frost), s, 0.005);
            for step in 2..=200 {
                let presence = step as f32 / 200.0;
                let next = rig.render(black, weight_look(frost), s, presence);
                let jump = worst(&last, &next);
                assert!(jump <= 10, "{pattern:?} {frost} {presence}: {jump}");
                last = next;
            }
            cases += 1;
        }
    }
    assert_eq!(cases, 30);
}

/// A frost gradient takes the frost away, not the blur of the folds: no edge
/// where its frost passes 0.01.
#[test]
fn attack_a_frost_gradient_keeps_the_folds() {
    let rig = Rig::new();
    for pattern in folding() {
        let s = surface(pattern, 48.0, 1.0, 17.0);
        let full = rig.render(black, weight_look(0.0101), s, 1.0);
        for (start, end) in [
            ([0.0, 0.0], [1.0, 0.0]),
            ([1.0, 1.0], [0.0, 0.0]),
            ([0.5, 0.4], [0.5, 0.6]),
        ] {
            let liquid = LiquidParams {
                frost_fade: Some(FrostFade { start, end }),
                ..LiquidParams::default()
            };
            let graded = rig.render_liquid(black, weight_look(0.0101), s, liquid, None);
            let off = worst(&full, &graded);
            assert!(off <= 1, "{pattern:?} {start:?}: {off}");
        }
    }
}

/// The gate moved from the frost of the pixel to the frost of the look: what
/// that newly blends in where nothing folds is under one level, also in lenses.
#[test]
fn attack_the_new_gate_shows_nothing_without_a_fold() {
    let new = Rig::new();
    let old = Rig::replacing(&[("if (look_a.x <= 0.01) {", "if (frost <= 0.01) {")]);
    let lens = GpuLens {
        rect: [128.0, 128.0, 60.0, 40.0],
        params: [40.0, 1.0, 1.0, 1.0],
        tint: [0.0; 4],
    };
    let flat = surface(GlassPattern::Smooth, 48.0, 0.0, 0.0);
    let mut cases = 0;
    for frost in [0.0, 0.01, 0.0101, 0.02, 0.05, 0.056, 0.2, 1.0] {
        for presence in [0.001, 0.02, 0.3, 1.0] {
            for paint in [black, detailed] {
                let liquid = LiquidParams {
                    presence,
                    ..LiquidParams::default()
                };
                let draw = |rig: &Rig| {
                    rig.render_liquid(paint, weight_look(frost), flat, liquid, Some(lens))
                };
                let off = worst(&draw(&new), &draw(&old));
                assert!(off <= 1, "{frost} {presence}: {off}");
                cases += 1;
            }
        }
    }
    assert_eq!(cases, 64);
}
