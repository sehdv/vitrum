//! GPU readback checks: a lens in a look with little frost reads the sharp picture only.

use super::*;
use crate::d3d::D3dContext;
use crate::liquid::{FrostFade, GpuLiquid, LiquidParams};
use crate::look::{GlassPreset, LookParams};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE, D3D11_CPU_ACCESS_READ, D3D11_MAP_READ,
    D3D11_MAPPED_SUBRESOURCE, D3D11_SUBRESOURCE_DATA, D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT,
    D3D11_USAGE_STAGING, ID3D11Texture2D,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_R32G32B32A32_FLOAT, DXGI_SAMPLE_DESC,
};

const SIZE: u32 = 256;

/// Pixels of the pane far from every lens and its contact shadow.
const PANE: [(u32, u32); 2] = [(80, 40), (200, 40)];
/// Pixels deep inside the first lens, and inside the second.
const LENS_A: (u32, u32) = (80, 128);
const LENS_B: (u32, u32) = (148, 128);
/// Between the lenses: inside the joined shape only when both are drawn and merged.
const BRIDGE: (u32, u32) = (113, 128);

fn texture(
    ctx: &D3dContext,
    format: DXGI_FORMAT,
    bind: u32,
    staging: bool,
    data: Option<Vec<u8>>,
) -> ID3D11Texture2D {
    let desc = D3D11_TEXTURE2D_DESC {
        Width: SIZE,
        Height: SIZE,
        MipLevels: 1,
        ArraySize: 1,
        Format: format,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Usage: if staging {
            D3D11_USAGE_STAGING
        } else {
            D3D11_USAGE_DEFAULT
        },
        BindFlags: bind,
        CPUAccessFlags: if staging {
            D3D11_CPU_ACCESS_READ.0 as u32
        } else {
            0
        },
        MiscFlags: 0,
    };
    let init = data.as_ref().map(|d| D3D11_SUBRESOURCE_DATA {
        pSysMem: d.as_ptr().cast(),
        SysMemPitch: SIZE * 4,
        SysMemSlicePitch: 0,
    });
    let mut out = None;
    // SAFETY: `data` holds SIZE x SIZE four-byte texels and lives through the call.
    unsafe {
        ctx.device
            .CreateTexture2D(&desc, init.as_ref().map(std::ptr::from_ref), Some(&mut out))
            .expect("texture");
    }
    out.expect("texture")
}

/// A black sharp picture under a white blurred one: a pixel is its share of the blur.
struct Rig {
    ctx: D3dContext,
    pipeline: GlassPipeline,
    sharp: ID3D11ShaderResourceView,
    blurred: ID3D11ShaderResourceView,
}

fn view(ctx: &D3dContext, paint: impl Fn(u32, u32) -> u8) -> ID3D11ShaderResourceView {
    let data = (0..SIZE * SIZE)
        .flat_map(|i| [paint(i % SIZE, i / SIZE); 4])
        .collect();
    let bind = D3D11_BIND_SHADER_RESOURCE.0 as u32;
    let source = texture(ctx, DXGI_FORMAT_B8G8R8A8_UNORM, bind, false, Some(data));
    let mut view = None;
    // SAFETY: the texture has the shader-resource flag.
    unsafe {
        ctx.device
            .CreateShaderResourceView(&source, None, Some(&mut view))
            .expect("view");
    }
    view.expect("view")
}

impl Rig {
    fn new() -> Self {
        let ctx = D3dContext::new().expect("D3D11 device");
        let pipeline = GlassPipeline::new(&ctx.device).expect("pipeline");
        let sharp = view(&ctx, |_, _| 0);
        let blurred = view(&ctx, |_, _| 255);
        Self {
            ctx,
            pipeline,
            sharp,
            blurred,
        }
    }

    /// Two lenses at `LENS_A` and `LENS_B` in a look that shows its backdrop alone.
    fn render(&self, frost: f32, liquid: LiquidParams, count: u32) -> Vec<f32> {
        let mut lenses = [GpuLens::default(); MAX_LENSES];
        for (lens, at) in lenses.iter_mut().zip([LENS_A, LENS_B]) {
            *lens = lens_at(at, [30.0, 40.0]);
        }
        let mask = if count > 1 { 0b11 } else { 0 };
        self.draw(clear_look(frost), lenses, count, liquid.to_gpu(mask))
            .into_iter()
            .step_by(4)
            .collect()
    }

    /// Every channel of every pixel, unrounded.
    fn draw(
        &self,
        look: ResolvedLook,
        lenses: [GpuLens; MAX_LENSES],
        count: u32,
        liquid: GpuLiquid,
    ) -> Vec<f32> {
        let format = DXGI_FORMAT_R32G32B32A32_FLOAT;
        let target = texture(
            &self.ctx,
            format,
            D3D11_BIND_RENDER_TARGET.0 as u32,
            false,
            None,
        );
        let staging = texture(&self.ctx, format, 0, true, None);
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
            count,
            None,
            0.0,
            0.0,
        )
        .with_liquid(liquid);
        self.pipeline
            .draw(
                &self.ctx.context,
                &rtv.expect("target view"),
                &self.sharp,
                &self.blurred,
                (SIZE, SIZE),
                &constants,
            )
            .expect("draw");
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        let mut out = Vec::with_capacity((SIZE * SIZE) as usize);
        // SAFETY: both textures share size and format; each mapped row holds SIZE pixels of
        // four floats, and the map ends before `staging` is dropped.
        unsafe {
            self.ctx.context.CopyResource(&staging, &target);
            self.ctx
                .context
                .Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))
                .expect("map");
            for y in 0..SIZE as usize {
                let row = mapped.pData.cast::<u8>().add(y * mapped.RowPitch as usize);
                let row = std::slice::from_raw_parts(row.cast::<f32>(), SIZE as usize * 4);
                out.extend_from_slice(row);
            }
            self.ctx.context.Unmap(&staging, 0);
        }
        out
    }
}

fn lens_at(at: (u32, u32), half: [f32; 2]) -> GpuLens {
    GpuLens {
        rect: [at.0 as f32, at.1 as f32, half[0], half[1]],
        params: [12.0, 1.0, 1.0, 1.0],
        tint: [0.0; 4],
    }
}

fn clear_look(frost: f32) -> ResolvedLook {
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

fn smooth(frost: f32) -> f32 {
    let t = (frost / 0.35).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Draws one case and lists the pixels that differ from the blur they should have.
fn check(rig: &Rig, frost: f32, presence: f32, graded: bool, count: u32, wrong: &mut Vec<String>) {
    let liquid = LiquidParams {
        presence,
        merge_px: if count > 1 { 32.0 } else { 0.0 },
        frost_fade: graded.then_some(FrostFade {
            start: [0.0, 0.0],
            end: [1.0, 0.0],
        }),
        ..LiquidParams::default()
    };
    let image = rig.render(frost, liquid, count);
    // The pane: the look decides whether it blurs at all, presence and gradient how much.
    let pane = |x: u32| {
        let t = ((x as f32 + 0.5) / SIZE as f32).clamp(0.0, 1.0);
        let grade = if graded { t * t * (3.0 - 2.0 * t) } else { 1.0 };
        if frost > 0.01 {
            smooth(frost * presence * grade)
        } else {
            0.0
        }
    };
    // A lens: the same with its 0.18 of the frost, and no gradient.
    let lens = if frost * 0.18 > 0.01 {
        smooth(frost * presence * 0.18)
    } else {
        0.0
    };
    // Inside a lens: the pane under its contact shadow, covered by the lens as far as present.
    let covered = |x: u32| {
        let under = pane(x) * (1.0 - 0.18 * presence * (1.0 - presence));
        under + (lens - under) * presence
    };
    let mut expected: Vec<_> = PANE.iter().map(|&at| (at, pane(at.0))).collect();
    if count > 0 {
        expected.push((LENS_A, covered(LENS_A.0)));
    }
    if count > 1 {
        expected.push((LENS_B, covered(LENS_B.0)));
        expected.push((BRIDGE, covered(BRIDGE.0)));
    }
    for ((x, y), want) in expected {
        let got = image[(y * SIZE + x) as usize];
        // The smallest blur a wrong gate lets into a lens here is 8e-5.
        let off = (got - want).abs();
        if off.is_nan() || off > 1e-5 {
            wrong.push(format!(
                "frost {frost} presence {presence} graded {graded} lenses {count} \
                 ({x},{y}): {got}, want {want}"
            ));
        }
    }
}

fn assert_none(wrong: &[String]) {
    assert!(
        wrong.is_empty(),
        "{} wrong, first: {:#?}",
        wrong.len(),
        &wrong[..wrong.len().min(8)]
    );
}

#[test]
fn little_frost_keeps_the_blur_out_of_lenses_and_merged_groups() {
    let rig = Rig::new();
    let mut wrong = Vec::new();
    for frost in [0.0, 0.005, 0.01, 0.0101, 0.02, 0.05, 0.055] {
        for presence in [0.001, 0.3, 1.0] {
            for graded in [false, true] {
                for count in [1, 2] {
                    check(&rig, frost, presence, graded, count, &mut wrong);
                }
            }
        }
    }
    assert_none(&wrong);
}

#[test]
fn more_frost_blurs_lenses_and_the_pane_as_before() {
    let rig = Rig::new();
    let mut wrong = Vec::new();
    for frost in [0.056, 0.1, 0.3, 0.7, 1.0] {
        for presence in [0.001, 0.3, 1.0] {
            for graded in [false, true] {
                for count in [0, 1, 2] {
                    check(&rig, frost, presence, graded, count, &mut wrong);
                }
            }
        }
    }
    assert_none(&wrong);
}

/// The expected values are continuous in presence, so no step may jump.
#[test]
fn presence_never_takes_the_frost_past_the_gate_at_once() {
    let rig = Rig::new();
    let mut wrong = Vec::new();
    for frost in [0.056, 1.0] {
        for step in 1..=200 {
            check(&rig, frost, step as f32 / 200.0, false, 1, &mut wrong);
        }
    }
    assert_none(&wrong);
}

/// The old code as the answer: at presence 1 the frost at the pixel is the look's, so a gate
/// on it must draw every pixel the same, to the last bit, also at the edges of both gates.
#[test]
fn at_full_presence_the_gate_is_where_the_pixel_gate_was() {
    let new = Rig::new();
    let mut old = Rig::new();
    let mut source = VITRUM_GLASS_PS_HLSL.to_string();
    for (now, before) in [
        (
            "look_a.x * 0.18 <= 0.01 ? 0.0 : frost * 0.18,",
            "frost * 0.18,",
        ),
        ("if (look_a.x <= 0.01) {", "if (frost <= 0.01) {"),
    ] {
        assert!(source.contains(now), "moved: {now}");
        source = source.replace(now, before);
    }
    old.pipeline.ps = create_pixel_shader(&old.ctx.device, &source, "ps_glass").expect("control");
    let mut frosts = vec![-1.0, -0.0, 7.0, f32::NAN, f32::INFINITY, f32::MIN_POSITIVE];
    for edge in [0.01_f32, 0.01 / 0.18] {
        frosts
            .extend((-8..=8).map(|ulps| f32::from_bits(edge.to_bits().wrapping_add_signed(ulps))));
    }
    frosts.extend((0..=140).map(|i| i as f32 * 0.0005));
    let cases = frosts.len();
    let mut wrong = Vec::new();
    for frost in frosts {
        for count in [1, 2] {
            let liquid = LiquidParams {
                merge_px: if count > 1 { 32.0 } else { 0.0 },
                ..LiquidParams::default()
            };
            let [a, b] = [&new, &old].map(|rig| rig.render(frost, liquid, count));
            let off = a.iter().zip(&b).filter(|(a, b)| a.to_bits() != b.to_bits());
            if off.count() > 0 {
                wrong.push(format!(
                    "frost {frost} ({:#x}) lenses {count}",
                    frost.to_bits()
                ));
            }
        }
    }
    assert_eq!(cases, 181);
    assert_none(&wrong);
}

/// A lens that reads the sharp picture only looks as in a look without any frost, whatever
/// else it does to it: bends, splits and tints it, overlaps another or joins it.
#[test]
fn a_bending_tinted_lens_in_a_clear_look_looks_as_without_frost() {
    let mut rig = Rig::new();
    rig.sharp = view(&rig.ctx, |x, y| (x * 37 + y * 91) as u8);
    let centres = [(80, 128), (120, 120), (176, 128), (128, 190)];
    let core = || {
        centres.iter().flat_map(|&(cx, cy)| {
            (cy - 6..=cy + 6).flat_map(move |y| (cx - 6..=cx + 6).map(move |x| (x, y)))
        })
    };
    let mut lenses = [GpuLens::default(); MAX_LENSES];
    for (slot, (lens, at)) in lenses.iter_mut().zip(centres).enumerate() {
        *lens = lens_at(at, [30.0, 22.0]);
        lens.params[2] = 0.5 + slot as f32 * 0.5;
        lens.tint = [0.2, 0.6, 0.9, slot as f32 * 0.3];
    }
    let (mut cases, mut wrong) = (0, Vec::new());
    for (merge_px, mask, power) in [(0.0, 0, 2.0), (24.0, 0b0011, 2.0), (64.0, 0b1111, 5.0)] {
        for (refraction, dispersion) in [(0.0, 0.0), (0.6, 0.0), (1.0, 1.0)] {
            let draw = |frost| {
                let look = ResolvedLook {
                    refraction,
                    dispersion,
                    rim_light: 1.0,
                    ..clear_look(frost)
                };
                let liquid = LiquidParams {
                    merge_px,
                    lens_corner_power: power,
                    ..LiquidParams::default()
                };
                rig.draw(look, lenses, 4, liquid.to_gpu(mask))
            };
            let differ = |a: &[f32], b: &[f32]| {
                core()
                    .filter(|&(x, y)| {
                        let i = ((y * SIZE + x) * 4) as usize;
                        a[i..i + 4] != b[i..i + 4]
                    })
                    .count()
            };
            let sharp = draw(0.0);
            // The comparison does see the blur once the frost is large.
            assert!(differ(&sharp, &draw(1.0)) > 500, "blind at {merge_px}");
            for frost in [0.005, 0.0101, 0.02, 0.04, 0.055] {
                cases += 1;
                let off = differ(&sharp, &draw(frost));
                if off > 0 {
                    wrong.push(format!(
                        "frost {frost} merge {merge_px} bend {refraction}/{dispersion}: {off} px"
                    ));
                }
            }
        }
    }
    assert_eq!(cases, 45);
    assert_none(&wrong);
}
