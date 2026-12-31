//! GPU readback checks: the image blurs where the surface relief folds it.

use super::*;
use crate::blur::BlurPyramid;
use crate::d3d::D3dContext;
use crate::look::{GlassPreset, LookParams};
use crate::quality::{QualityTier, scaled_blur_dimensions};
use crate::surface::{GlassPattern, SurfaceRelief};
use crate::types::TextureRegion;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE, D3D11_SUBRESOURCE_DATA,
    D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT, ID3D11Texture2D,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};

const SIZE: u32 = 256;
const HALF: f32 = 110.0;
const RADIUS: f32 = 20.0;
const FOLD_LINE: &str =
    "fold = smoothstep(0.8, 1.8, max(length(ddx(relief)), length(ddy(relief))));";

type Paint = fn(u32, u32) -> [u8; 3];

/// What is bound as the blurred image.
#[derive(Clone, Copy)]
enum Blur {
    /// The pipeline's own blur of the sharp image.
    Real,
    Solid([u8; 3]),
}

fn lines(x: u32, y: u32) -> [u8; 3] {
    [if x % 12 == 0 || (x + y) % 12 == 0 {
        0
    } else {
        255
    }; 3]
}

fn detailed(x: u32, y: u32) -> [u8; 3] {
    let n = (x / 3 * 37 + y / 5 * 91 + (x / 7) * (y / 2) * 13) % 251;
    [n as u8, (n * 3 % 251) as u8, (x ^ y) as u8]
}

fn black(_: u32, _: u32) -> [u8; 3] {
    [0; 3]
}

fn grey_x(x: u32, _: u32) -> [u8; 3] {
    [x as u8; 3]
}

fn neutral(frost: f32, refraction: f32) -> ResolvedLook {
    ResolvedLook {
        frost,
        tint_rgb: [0.0; 3],
        tint_alpha: 0.0,
        refraction,
        dispersion: 0.0,
        saturation: 1.0,
        rim_light: 0.0,
        grain: 0.0,
        ..LookParams::from_preset(GlassPreset::Liquid).resolve(0.5)
    }
}

/// The shader before this change: the same source without the fold.
fn control() -> String {
    assert!(VITRUM_GLASS_PS_HLSL.contains(FOLD_LINE), "fold line moved");
    VITRUM_GLASS_PS_HLSL.replace(FOLD_LINE, "")
}

struct Rig {
    ctx: D3dContext,
    new: GlassPipeline,
    old: GlassPipeline,
    /// Changes the constants of every draw: another pane, a shadow, a cursor.
    tweak: fn(&mut GlassConstants),
}

impl Rig {
    fn new() -> Self {
        let ctx = D3dContext::new().expect("D3D11 device");
        let new = GlassPipeline::new(&ctx.device).expect("pipeline");
        let mut old = GlassPipeline::new(&ctx.device).expect("pipeline");
        old.ps = create_pixel_shader(&ctx.device, &control(), "ps_glass").expect("control");
        Self {
            ctx,
            new,
            old,
            tweak: |_| {},
        }
    }

    fn texture(&self, paint: impl Fn(u32, u32) -> [u8; 3]) -> ID3D11ShaderResourceView {
        let mut data = Vec::new();
        for y in 0..SIZE {
            for x in 0..SIZE {
                let [r, g, b] = paint(x, y);
                data.extend_from_slice(&[b, g, r, 255]);
            }
        }
        let desc = texture_desc(D3D11_BIND_SHADER_RESOURCE.0 as u32);
        let init = D3D11_SUBRESOURCE_DATA {
            pSysMem: data.as_ptr().cast(),
            SysMemPitch: SIZE * 4,
            SysMemSlicePitch: 0,
        };
        let (mut texture, mut srv) = (None::<ID3D11Texture2D>, None);
        // SAFETY: `data` holds SIZE x SIZE BGRA texels and the view matches the bind flag.
        unsafe {
            self.ctx
                .device
                .CreateTexture2D(&desc, Some(&init), Some(&mut texture))
                .expect("source");
            self.ctx
                .device
                .CreateShaderResourceView(texture.as_ref().expect("source"), None, Some(&mut srv))
                .expect("source view");
        }
        srv.expect("source view")
    }

    /// BGRA pixels drawn by `pipeline` for a window that covers the whole capture.
    #[allow(clippy::too_many_arguments)]
    fn render(
        &self,
        pipeline: &GlassPipeline,
        paint: Paint,
        blur: Blur,
        look: ResolvedLook,
        surface: [f32; 4],
        bevel: f32,
        lens: Option<GpuLens>,
    ) -> Vec<u8> {
        let sharp = self.texture(paint);
        let mut pyramid = BlurPyramid::new(&self.ctx.device).expect("blur");
        let blurred = match blur {
            Blur::Solid(colour) => self.texture(|_, _| colour),
            Blur::Real => {
                let tier = QualityTier::default();
                pyramid
                    .run(
                        &self.ctx.device,
                        &self.ctx.context,
                        &sharp,
                        (SIZE, SIZE),
                        [0.0, 0.0, 1.0, 1.0],
                        scaled_blur_dimensions(SIZE, SIZE, tier),
                        tier.clamp_passes(look.blur_passes),
                        look.blur_offset,
                    )
                    .expect("blur run")
                    .0
                    .clone()
            }
        };
        let desc = texture_desc(D3D11_BIND_RENDER_TARGET.0 as u32);
        let (mut target, mut rtv) = (None, None);
        // SAFETY: the view matches the bind flag of the texture.
        unsafe {
            self.ctx
                .device
                .CreateTexture2D(&desc, None, Some(&mut target))
                .expect("target");
            self.ctx
                .device
                .CreateRenderTargetView(target.as_ref().expect("target"), None, Some(&mut rtv))
                .expect("target view");
        }
        let mut lenses = [GpuLens::default(); MAX_LENSES];
        lenses[0] = lens.unwrap_or_default();
        let c = SIZE as f32 / 2.0;
        let mut constants = GlassConstants::build(
            (SIZE, SIZE),
            [0.0, 0.0, 1.0, 1.0],
            ResolvedShape {
                center: [c, c],
                half_size: [HALF; 2],
                corner_radius: RADIUS,
                squircle_power: 2.0,
                bevel_width: bevel,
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
        .with_surface(surface);
        (self.tweak)(&mut constants);
        pipeline
            .draw(
                &self.ctx.context,
                &rtv.expect("target view"),
                &sharp,
                &blurred,
                (SIZE, SIZE),
                &constants,
            )
            .expect("draw");
        self.ctx
            .readback_region_bgra(
                &target.expect("target"),
                TextureRegion {
                    x: 0,
                    y: 0,
                    width: SIZE,
                    height: SIZE,
                },
            )
            .expect("readback")
    }

    /// The new and the old picture of the same scene.
    fn both(
        &self,
        paint: Paint,
        blur: Blur,
        look: ResolvedLook,
        surface: [f32; 4],
        bevel: f32,
        lens: Option<GpuLens>,
    ) -> [Vec<u8>; 2] {
        [&self.new, &self.old].map(|p| self.render(p, paint, blur, look, surface, bevel, lens))
    }
}

fn texture_desc(bind: u32) -> D3D11_TEXTURE2D_DESC {
    D3D11_TEXTURE2D_DESC {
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
    }
}

fn sdf(x: i32, y: i32) -> f32 {
    let q = [x, y].map(|v| (v as f32 + 0.5 - SIZE as f32 / 2.0).abs() - (HALF - RADIUS));
    q[0].max(0.0).hypot(q[1].max(0.0)) + q[0].max(q[1]).min(0.0) - RADIUS
}

/// Pixels fully inside the pane.
fn inside() -> impl Iterator<Item = (i32, i32)> {
    (0..SIZE as i32)
        .flat_map(|y| (0..SIZE as i32).map(move |x| (x, y)))
        .filter(|&(x, y)| sdf(x, y) < -1.0)
}

fn pixel(image: &[u8], x: i32, y: i32) -> &[u8] {
    &image[(y as usize * SIZE as usize + x as usize) * 4..][..4]
}

/// Pixels that differ by more than 96 from seven of their eight neighbours: a lone dot. A clean
/// 1 px line never counts, unlike with four neighbours, where each diagonal line does.
fn dots(image: &[u8]) -> usize {
    inside()
        .filter(|&(x, y)| {
            (-1..=1)
                .flat_map(|dy| (-1..=1).map(move |dx| (dx, dy)))
                .filter(|&(dx, dy)| {
                    let other = pixel(image, x + dx, y + dy);
                    (0..3).any(|c| pixel(image, x, y)[c].abs_diff(other[c]) > 96)
                })
                .count()
                >= 7
        })
        .count()
}

#[test]
fn folding_patterns_leave_fewer_lone_dots() {
    let rig = Rig::new();
    for preset in [
        GlassPreset::Hammered,
        GlassPreset::Seeded,
        GlassPreset::Diamond,
    ] {
        let params = LookParams::from_preset(preset);
        let [new, old] = rig.both(
            lines,
            Blur::Real,
            params.resolve(0.5),
            params.surface.to_gpu(),
            10.0,
            None,
        );
        let (before, after) = (dots(&old), dots(&new));
        println!("{preset:?} lone dots: {before} -> {after}");
        // Its wide taper leaves little to fold, so the fold may only not leave too many.
        if preset == GlassPreset::Hammered {
            assert!(after <= 300, "{preset:?}: {before} -> {after}");
            continue;
        }
        assert!(
            before > 400,
            "{preset:?}: the measure finds no fault: {before}"
        );
        assert!(after * 4 <= before * 3, "{preset:?}: {before} -> {after}");
    }
}

/// A smaller pane off the pixel quads, so that its edge cuts them, with a shadow around it.
fn odd_pane_with_shadow(c: &mut GlassConstants) {
    c.shape_rect = [127.0, 129.0, 61.0, 35.0];
    c.shadow_params = [0.6, 14.0, 5.0, c.shadow_params[3]];
}

fn surfaces() -> impl Iterator<Item = (GlassPattern, [f32; 4])> {
    let shapes = [
        (4.0, 1.0, 0.0),
        (14.0, 0.65, 90.0),
        (36.0, 0.6, 33.0),
        (48.0, 1.0, -60.0),
        (400.0, 1.0, 200.0),
        (32.0, 1.0, f32::MAX),
    ];
    GlassPattern::ALL.into_iter().flat_map(move |pattern| {
        shapes.map(|(scale, depth, angle)| {
            let surface = SurfaceRelief::new(pattern, scale, depth, angle).to_gpu();
            (pattern, surface)
        })
    })
}

/// A shader that takes `ddx` after the early return reads lanes that have left, and two draws
/// of one scene differ. Unknown ids take the branch too.
#[test]
fn every_surface_draws_the_same_every_time() {
    let mut rig = Rig::new();
    let look = LookParams::from_preset(GlassPreset::Frosted).resolve(0.5);
    let unknown = [(GlassPattern::Smooth, [11.0, 32.0, 1.0, 0.7])];
    let mut cases = 0;
    for tweak in [|_: &mut GlassConstants| {}, odd_pane_with_shadow] {
        rig.tweak = tweak;
        for (pattern, surface) in surfaces().chain(unknown) {
            let draw = || rig.render(&rig.new, detailed, Blur::Real, look, surface, 24.0, None);
            let first = draw();
            for _ in 0..6 {
                assert!(draw() == first, "{pattern:?} {surface:?}");
            }
            cases += 1;
        }
    }
    assert_eq!(cases, 2 * (11 * 6 + 1));
}

/// With a black sharp and a white blurred image the output is the blur weight: the fold may
/// only add to it, alike in all three colours, and nothing outside the pane may move.
#[test]
fn the_fold_only_adds_blur_and_only_on_the_pane() {
    let mut rig = Rig::new();
    let mut cases = 0;
    let mut raised = 0_usize;
    for tweak in [|_: &mut GlassConstants| {}, odd_pane_with_shadow] {
        rig.tweak = tweak;
        for (pattern, surface) in surfaces() {
            for frost in [0.011, 0.14, 1.0] {
                for dispersion in [0.0, 1.0] {
                    let look = ResolvedLook {
                        dispersion,
                        ..neutral(frost, 1.0)
                    };
                    let [new, old] =
                        rig.both(black, Blur::Solid([255; 3]), look, surface, 24.0, None);
                    for (i, (n, o)) in new.chunks(4).zip(old.chunks(4)).enumerate() {
                        let case = || {
                            let (x, y) = (i % 256, i / 256);
                            format!(
                                "{pattern:?} {surface:?} frost={frost} disp={dispersion} ({x},{y})"
                            )
                        };
                        assert!(
                            n.iter().zip(o).all(|(n, o)| n >= o),
                            "{}: {n:?} {o:?}",
                            case()
                        );
                        assert_eq!(n[3], o[3], "{}", case());
                        assert!(n[0] == n[1] && n[1] == n[2], "{}: {n:?}", case());
                        raised += usize::from(n != o);
                    }
                    cases += 1;
                }
            }
        }
    }
    assert_eq!(cases, 2 * 11 * 6 * 3 * 2);
    assert!(raised > 100_000, "{raised}");
}

/// The shader skips the fold at frost 0.01 and less, where the renderer binds the whole capture
/// as the blurred image. Both sides must agree on that limit.
#[test]
fn a_look_has_no_blur_passes_exactly_when_the_shader_skips_the_blur() {
    let base = LookParams::from_preset(GlassPreset::Hammered);
    let near = [0.0099, 0.01, 0.010_001, f32::NAN, -1.0, 7.0];
    for frost in (0..=1000).map(|i| i as f32 / 1000.0).chain(near) {
        let look = LookParams { frost, ..base }.resolve(0.5);
        for tier in [
            QualityTier::Performance,
            QualityTier::Balanced,
            QualityTier::Ultra,
        ] {
            assert_eq!(
                tier.clamp_passes(look.blur_passes) == 0,
                look.frost <= 0.01,
                "frost {frost} {tier:?}"
            );
        }
    }
}

#[test]
fn nothing_changes_without_a_folding_pane() {
    let rig = Rig::new();
    let lens = GpuLens {
        rect: [128.0, 128.0, 60.0, 40.0],
        params: [40.0, 1.0, 1.0, 1.0],
        tint: [0.0; 4],
    };
    for preset in GlassPreset::ALL {
        let params = LookParams::from_preset(preset);
        let look = params.resolve(0.5);
        if params.surface.pattern == GlassPattern::Smooth {
            let [new, old] = rig.both(detailed, Blur::Real, look, [0.0; 4], 24.0, Some(lens));
            assert!(new == old, "{preset:?}");
        }
    }
    for pattern in GlassPattern::ALL {
        for (scale, angle) in [(4.0, 0.0), (36.0, 30.0), (400.0, 200.0)] {
            let surface = SurfaceRelief::new(pattern, scale, 1.0, angle).to_gpu();
            // Without a blurred image nothing may be read from its slot.
            for frost in [0.0, 0.01] {
                let [new, old] = rig.both(
                    detailed,
                    Blur::Solid([255, 0, 255]),
                    neutral(frost, 1.0),
                    surface,
                    24.0,
                    None,
                );
                assert!(new == old, "{pattern:?} scale={scale} frost={frost}");
            }
            // A lens stays sharp over a folding pane.
            let [new, old] = rig.both(
                detailed,
                Blur::Real,
                neutral(0.3, 1.0),
                surface,
                24.0,
                Some(lens),
            );
            for y in 100..156 {
                for x in 80..176 {
                    assert_eq!(
                        pixel(&new, x, y),
                        pixel(&old, x, y),
                        "{pattern:?} lens ({x},{y})"
                    );
                }
            }
        }
    }
}

fn smooth_step(lo: f32, hi: f32, v: f32) -> f32 {
    let t = ((v - lo) / (hi - lo)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn frac(v: f32) -> f32 {
    v - v.floor()
}

fn rod(v: f32) -> f32 {
    let t = frac(v) * 2.0 - 1.0;
    -t * 0.19_f32.sqrt() / (1.0 - 0.81 * t * t).sqrt()
}

fn ridge(v: f32) -> f32 {
    smooth_step(-0.03, 0.03, (frac(v + 0.25) - 0.5).abs() - 0.25) * 2.0 - 1.0
}

/// The relief shift in px of the patterns with a closed form, as the shader writes it.
fn shift(pattern: GlassPattern, x: i32, y: i32, scale: f32, depth: f32, angle: f32) -> [f32; 2] {
    let (sin, cos) = angle.to_radians().sin_cos();
    let p = [x, y].map(|v| v as f32 + 0.5 - SIZE as f32 / 2.0);
    let q = [cos * p[0] + sin * p[1], cos * p[1] - sin * p[0]].map(|v| v / scale);
    let half = std::f32::consts::FRAC_1_SQRT_2;
    let mut s = match pattern {
        GlassPattern::Fluted => [frac(q[0]) * 2.0 - 1.0, 0.0],
        GlassPattern::Reeded => [rod(q[0]), 0.0],
        GlassPattern::CrossReeded => [rod(q[0]), rod(q[1])],
        GlassPattern::Prismatic => [ridge(q[0]), 0.0],
        GlassPattern::Diamond => {
            let r = [ridge((q[0] + q[1]) * half), ridge((q[1] - q[0]) * half)];
            [(r[0] - r[1]) * half, (r[0] + r[1]) * half]
        }
        _ => unreachable!("no closed form"),
    };
    let len = s[0].hypot(s[1]).max(1.0);
    s = s.map(|v| v / len * depth * (scale * 0.5).min(24.0));
    [cos * s[0] - sin * s[1], sin * s[0] + cos * s[1]]
}

const CLOSED: [GlassPattern; 5] = [
    GlassPattern::Fluted,
    GlassPattern::Reeded,
    GlassPattern::CrossReeded,
    GlassPattern::Prismatic,
    GlassPattern::Diamond,
];

/// A black sharp and a white blurred image: the output is the blur weight.
#[test]
fn blur_weight_is_none_on_gentle_slopes_and_full_on_folds() {
    let rig = Rig::new();
    let mut checked = [0_usize; 2];
    for pattern in CLOSED {
        for (scale, depth, angle) in [
            (28.0, 0.7, 0.0),
            (48.0, 1.0, 30.0),
            (14.0, 0.65, 90.0),
            (400.0, 1.0, -135.0),
        ] {
            let surface = SurfaceRelief::new(pattern, scale, depth, angle).to_gpu();
            // Just above the frost threshold, so the look's own blur is about 1/255.
            for refraction in [0.0, 1.0] {
                let [new, old] = rig.both(
                    black,
                    Blur::Solid([255; 3]),
                    neutral(0.011, refraction),
                    surface,
                    40.0,
                    None,
                );
                for (x, y) in inside() {
                    let at = |dx, dy| shift(pattern, x + dx, y + dy, scale, depth, angle);
                    let step = |a: [f32; 2], b: [f32; 2]| (a[0] - b[0]).hypot(a[1] - b[1]);
                    // The derivative may come from any pair of the pixel's 2x2 quad.
                    let (qx, qy) = (-(x & 1), -(y & 1));
                    let across = [qy, qy + 1].map(|dy| step(at(qx, dy), at(qx + 1, dy)));
                    let down = [qx, qx + 1].map(|dx| step(at(dx, qy), at(dx, qy + 1)));
                    let case = || format!("{pattern:?} scale={scale} angle={angle} ({x},{y})");
                    if across.iter().chain(&down).all(|&v| v < 0.75) {
                        checked[0] += 1;
                        assert_eq!(pixel(&new, x, y), pixel(&old, x, y), "{}", case());
                    } else if across.iter().all(|&v| v > 1.9) || down.iter().all(|&v| v > 1.9) {
                        checked[1] += 1;
                        assert!(
                            pixel(&new, x, y)[0] >= 254,
                            "{}: {:?}",
                            case(),
                            pixel(&new, x, y)
                        );
                    }
                }
            }
        }
    }
    assert!(checked[0] > 100_000 && checked[1] > 10_000, "{checked:?}");
}

#[test]
fn ribbed_presets_change_only_next_to_their_grooves() {
    let rig = Rig::new();
    for (preset, period) in [
        (GlassPreset::Fluted, 1.0),
        (GlassPreset::Reeded, 1.0),
        (GlassPreset::CrossReeded, 1.0),
        (GlassPreset::Prismatic, 0.5),
    ] {
        let params = LookParams::from_preset(preset);
        let scale = params.surface.scale_px;
        let [new, old] = rig.both(
            grey_x,
            Blur::Solid([255, 0, 0]),
            params.resolve(0.5),
            params.surface.to_gpu(),
            10.0,
            None,
        );
        let off_groove = |v: i32| {
            let q = (v as f32 + 0.5 - SIZE as f32 / 2.0) / scale;
            (q - (q / period).round() * period).abs() * scale
        };
        let mut farthest = 0.0_f32;
        for (x, y) in inside() {
            if pixel(&new, x, y) != pixel(&old, x, y) {
                let mut off = off_groove(x);
                if preset == GlassPreset::CrossReeded {
                    off = off.min(off_groove(y));
                }
                farthest = farthest.max(off);
            }
        }
        assert!(
            farthest <= 2.0,
            "{preset:?}: changed {farthest} px from a groove"
        );
    }
}
