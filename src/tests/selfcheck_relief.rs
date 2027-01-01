//! GPU readback checks for the relief patterns: sample shift, highlight and flat cases.

use super::*;
use crate::d3d::D3dContext;
use crate::look::{GlassPreset, LookParams};
use crate::surface::{GlassPattern, SurfaceRelief};
use crate::types::TextureRegion;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE, D3D11_SUBRESOURCE_DATA,
    D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};

const SIZE: u32 = 256;
const HALF: f32 = 110.0;
const RADIUS: f32 = 20.0;
const BEVEL: f32 = 10.0;
const FLAT: [f32; 4] = [0.0, 24.0, 0.0, 0.0];

fn gpu(pattern: GlassPattern, scale: f32, depth: f32, angle_deg: f32) -> [f32; 4] {
    SurfaceRelief::new(pattern, scale, depth, angle_deg).to_gpu()
}

/// No tint, highlights, grain, frost or refraction: the output is the sampled backdrop.
fn neutral() -> ResolvedLook {
    ResolvedLook {
        frost: 0.0,
        tint_rgb: [0.0; 3],
        tint_alpha: 0.0,
        refraction: 0.0,
        dispersion: 0.0,
        saturation: 1.0,
        rim_light: 0.0,
        grain: 0.0,
        ..LookParams::from_preset(GlassPreset::Liquid).resolve(0.5)
    }
}

/// Every optical effect at once.
fn rich() -> ResolvedLook {
    ResolvedLook {
        refraction: 1.0,
        dispersion: 1.0,
        rim_light: 1.0,
        ..LookParams::from_preset(GlassPreset::Frosted).resolve(0.5)
    }
}

/// Signed distance to the test shape, `p` relative to its centre.
fn sdf(p: [f32; 2], half: [f32; 2], radius: f32) -> f32 {
    let q = [0, 1].map(|i| p[i].abs() - (half[i] - radius));
    q[0].max(0.0).hypot(q[1].max(0.0)) + q[0].max(q[1]).min(0.0) - radius
}

/// Every pixel centre relative to the shape centre.
fn pixels() -> impl Iterator<Item = (u32, u32, [f32; 2])> {
    (0..SIZE).flat_map(|y| {
        (0..SIZE).map(move |x| {
            let c = SIZE as f32 / 2.0;
            (x, y, [x as f32 + 0.5 - c, y as f32 + 0.5 - c])
        })
    })
}

#[derive(PartialEq)]
struct Image(Vec<u8>);

impl Image {
    fn rgba(&self, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * SIZE + x) * 4) as usize;
        let p = &self.0[i..i + 4];
        [p[2], p[1], p[0], p[3]]
    }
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

    /// Renders a capture painted by `paint` (RGB); the blur input is the capture itself.
    fn render(
        &self,
        paint: fn(u32, u32) -> [u8; 3],
        look: ResolvedLook,
        surface: [f32; 4],
        lens: Option<GpuLens>,
    ) -> Image {
        let mut data = Vec::new();
        for y in 0..SIZE {
            for x in 0..SIZE {
                let [r, g, b] = paint(x, y);
                data.extend_from_slice(&[b, g, r, 255]);
            }
        }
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
        let init = D3D11_SUBRESOURCE_DATA {
            pSysMem: data.as_ptr().cast(),
            SysMemPitch: SIZE * 4,
            SysMemSlicePitch: 0,
        };
        let out_desc = D3D11_TEXTURE2D_DESC {
            BindFlags: D3D11_BIND_RENDER_TARGET.0 as u32,
            ..desc
        };
        let device = &self.ctx.device;
        let (mut src, mut srv, mut dst, mut rtv) = (None, None, None, None);
        // SAFETY: `data` holds SIZE x SIZE BGRA texels as described, and each view matches
        // the bind flag of its texture.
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

        let mut lenses = [GpuLens::default(); MAX_LENSES];
        lenses[0] = lens.unwrap_or_default();
        let c = SIZE as f32 / 2.0;
        let constants = GlassConstants::build(
            (SIZE, SIZE),
            [0.0, 0.0, 1.0, 1.0],
            ResolvedShape {
                center: [c, c],
                half_size: [HALF; 2],
                corner_radius: RADIUS,
                squircle_power: 2.0,
                bevel_width: BEVEL,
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
        Image(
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
                .expect("readback"),
        )
    }
}

/// Linear ramps: the value read back is the sampled position minus half a texel.
fn grey_x(x: u32, _: u32) -> [u8; 3] {
    [x as u8; 3]
}

fn grey_y(_: u32, y: u32) -> [u8; 3] {
    [y as u8; 3]
}

fn grey(_: u32, _: u32) -> [u8; 3] {
    [128; 3]
}

/// Uneven blocks, so every shift changes what is seen.
fn detailed(x: u32, y: u32) -> [u8; 3] {
    let n = (x / 3 * 37 + y / 5 * 91 + (x / 7) * (y / 2) * 13) % 251;
    [n as u8, (n * 3 % 251) as u8, (x ^ y) as u8]
}

fn frac(v: f32) -> f32 {
    v - v.floor()
}

fn rod(v: f32) -> f32 {
    let t = frac(v) * 2.0 - 1.0;
    -t * 0.19_f32.sqrt() / (1.0 - 0.81 * t * t).sqrt()
}

fn ridge(v: f32) -> f32 {
    let f = (frac(v + 0.25) - 0.5).abs() - 0.25;
    let s = ((f + 0.03) / 0.06).clamp(0.0, 1.0);
    s * s * (3.0 - 2.0 * s) * 2.0 - 1.0
}

/// The written slope of the four closed-form patterns, turned into screen space.
/// `None` next to a sawtooth jump, where rounding decides the side.
fn spec_slope(pattern: GlassPattern, p: [f32; 2], scale: f32, angle_deg: f32) -> Option<[f32; 2]> {
    let (sin, cos) = angle_deg.to_radians().sin_cos();
    let q = [
        (cos * p[0] + sin * p[1]) / scale,
        (cos * p[1] - sin * p[0]) / scale,
    ];
    if q.iter().any(|v| (v - v.round()).abs() < 0.002) {
        return None;
    }
    let s = match pattern {
        GlassPattern::Fluted => [frac(q[0]) * 2.0 - 1.0, 0.0],
        GlassPattern::Reeded => [rod(q[0]), 0.0],
        GlassPattern::CrossReeded => [rod(q[0]), rod(q[1])],
        GlassPattern::Prismatic => [ridge(q[0]), 0.0],
        GlassPattern::Diamond => {
            let k = std::f32::consts::FRAC_1_SQRT_2;
            let (a, b) = (ridge((q[0] + q[1]) * k), ridge((q[1] - q[0]) * k));
            [(a - b) * k, (a + b) * k]
        }
        _ => unreachable!("no closed form"),
    };
    let len = s[0].hypot(s[1]).max(1.0);
    Some([
        (cos * s[0] - sin * s[1]) / len,
        (sin * s[0] + cos * s[1]) / len,
    ])
}

#[test]
fn line_patterns_shift_samples_as_written() {
    let rig = Rig::new();
    for pattern in [
        GlassPattern::Fluted,
        GlassPattern::Reeded,
        GlassPattern::CrossReeded,
        GlassPattern::Prismatic,
    ] {
        for (scale, depth, angle) in [(28.0, 1.0, 0.0), (64.0, 0.5, 90.0), (120.0, 0.8, 30.0)] {
            let surface = gpu(pattern, scale, depth, angle);
            let images = [grey_x, grey_y].map(|paint| rig.render(paint, neutral(), surface, None));
            for (x, y, p) in pixels() {
                if sdf(p, [HALF; 2], RADIUS) > -BEVEL - 1.0 {
                    continue;
                }
                let Some(s) = spec_slope(pattern, p, scale, angle) else {
                    continue;
                };
                for (axis, image) in images.iter().enumerate() {
                    let at = [x, y][axis] as f32;
                    let want = at + s[axis] * depth * (scale * 0.5).min(24.0);
                    let got = f32::from(image.rgba(x, y)[0]);
                    assert!(
                        (got - want).abs() <= 1.0,
                        "{pattern:?} scale={scale} angle={angle} axis={axis} at ({x},{y}): \
                         got {got} want {want}"
                    );
                }
            }
        }
    }
}

#[test]
fn patterns_differ_stay_opaque_and_repeat_exactly() {
    let rig = Rig::new();
    let render = |surface| rig.render(detailed, neutral(), surface, None);
    let images = GlassPattern::ALL.map(|pattern| {
        let surface = gpu(pattern, 32.0, 1.0, 0.0);
        let image = render(surface);
        assert!(image == render(surface), "{pattern:?} is not repeatable");
        for (x, y, p) in pixels() {
            if sdf(p, [HALF; 2], RADIUS) <= -0.8 {
                assert_eq!(image.rgba(x, y)[3], 255, "{pattern:?} at ({x},{y})");
            }
        }
        image
    });
    for (i, a) in images.iter().enumerate() {
        for (j, b) in images.iter().enumerate().skip(i + 1) {
            let changed = a.0.iter().zip(&b.0).filter(|(a, b)| a != b).count();
            assert!(changed > 1000, "patterns {i} and {j}: {changed} bytes");
        }
    }
    for pattern in &GlassPattern::ALL[1..] {
        let small = render(gpu(*pattern, 24.0, 1.0, 0.0));
        let large = render(gpu(*pattern, 96.0, 1.0, 0.0));
        assert!(small != large, "{pattern:?} ignores the scale");
    }
}

#[test]
fn flat_surfaces_give_the_smooth_pixels() {
    let rig = Rig::new();
    let smooth = rig.render(detailed, rich(), FLAT, None);
    for id in 0..=10 {
        let surface = [id as f32, 40.0, 0.0, 1.0];
        assert!(
            rig.render(detailed, rich(), surface, None) == smooth,
            "id {id}"
        );
    }
    let no_pattern = [0.0, 40.0, 1.0, 1.0];
    assert!(rig.render(detailed, rich(), no_pattern, None) == smooth);
}

#[test]
fn lens_interior_shows_no_relief() {
    let rig = Rig::new();
    let half = [60.0, 40.0];
    let c = SIZE as f32 / 2.0;
    let lens = GpuLens {
        rect: [c, c, half[0], half[1]],
        params: [40.0, 1.0, 1.0, 1.0],
        tint: [0.0; 4],
    };
    let smooth = rig.render(detailed, rich(), FLAT, Some(lens));
    for pattern in &GlassPattern::ALL[1..] {
        let surface = gpu(*pattern, 32.0, 1.0, 0.0);
        let image = rig.render(detailed, rich(), surface, Some(lens));
        assert!(image != smooth, "{pattern:?} shows nowhere");
        for (x, y, p) in pixels() {
            if sdf(p, half, 40.0) <= -0.8 {
                assert_eq!(
                    image.rgba(x, y),
                    smooth.rgba(x, y),
                    "{pattern:?} at ({x},{y})"
                );
            }
        }
    }
}

#[test]
fn total_displacement_stays_capped_at_every_scale() {
    let rig = Rig::new();
    let look = ResolvedLook {
        refraction: 1.0,
        dispersion: 1.0,
        ..neutral()
    };
    for pattern in &GlassPattern::ALL[1..] {
        for scale in [4.0, 48.0, 400.0] {
            let surface = gpu(*pattern, scale, 1.0, 45.0);
            let [gx, gy] = [grey_x, grey_y].map(|paint| rig.render(paint, look, surface, None));
            for (x, y, p) in pixels() {
                let d = sdf(p, [HALF; 2], RADIUS);
                if d > -0.8 {
                    continue;
                }
                let limit = if d < -BEVEL - 1.0 {
                    (scale * 0.5).min(24.0)
                } else {
                    24.0
                };
                let (a, b) = (gx.rgba(x, y), gy.rgba(x, y));
                for c in 0..3 {
                    let moved = (f32::from(a[c]) - x as f32).hypot(f32::from(b[c]) - y as f32);
                    assert!(
                        moved <= limit + 1.0,
                        "{pattern:?} scale={scale} channel={c} at ({x},{y}): moved {moved}"
                    );
                }
            }
        }
    }
}

#[test]
fn highlight_follows_the_written_formula_and_vanishes_on_flat_glass() {
    let rig = Rig::new();
    let lit = ResolvedLook {
        rim_light: 1.0,
        ..neutral()
    };
    let smooth = rig.render(grey, lit, FLAT, None);
    let light = [-0.48_f32, -0.78, 0.40];
    let norm = light.iter().map(|v| v * v).sum::<f32>().sqrt();
    let [lx, ly, lz] = light.map(|v| v / norm);
    for (depth, angle) in [(1.0, 0.0), (1.0, 90.0), (0.5, 270.0)] {
        let surface = gpu(GlassPattern::Fluted, 64.0, depth, angle);
        let image = rig.render(grey, lit, surface, None);
        let mut brightened = 0;
        for (x, y, p) in pixels() {
            if sdf(p, [HALF; 2], RADIUS) > -BEVEL - 1.0 {
                continue;
            }
            let Some(s) = spec_slope(GlassPattern::Fluted, p, 64.0, angle) else {
                continue;
            };
            let n = [-s[0] * depth, -s[1] * depth, 1.0];
            let len = n.iter().map(|v| v * v).sum::<f32>().sqrt();
            let facing = ((n[0] * lx + n[1] * ly + lz) / len).clamp(0.0, 1.0);
            let added = 0.35 * depth * (facing.powi(8) - lz.powi(8)) * 255.0;
            let want = f32::from(smooth.rgba(x, y)[0]) + added;
            let got = f32::from(image.rgba(x, y)[0]);
            assert!(
                (got - want).abs() <= 1.0,
                "depth={depth} angle={angle} at ({x},{y}): got {got} want {want}"
            );
            brightened += u32::from(image.rgba(x, y)[0] > smooth.rgba(x, y)[0]);
        }
        assert!(brightened > 500, "angle={angle}: {brightened} lit pixels");
    }
    let unlit = rig.render(grey, neutral(), FLAT, None);
    for pattern in &GlassPattern::ALL[1..] {
        let surface = gpu(*pattern, 32.0, 1.0, 0.0);
        assert!(
            rig.render(grey, neutral(), surface, None) == unlit,
            "{pattern:?} lights up without rim light"
        );
    }
}

#[test]
fn raw_surface_values_never_reach_the_gpu_unbounded() {
    let rig = Rig::new();
    let render = |surface| rig.render(detailed, rich(), surface, None);
    let flat = render(FLAT);
    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        for slot in 0..4 {
            let mut surface = [6.0, 32.0, 1.0, 0.0];
            surface[slot] = bad;
            assert!(render(surface) == flat, "slot {slot} = {bad}");
        }
    }
    for (raw, bounded) in [
        ([6.0, 0.0, 1.0, 0.0], [6.0, 4.0, 1.0, 0.0]),
        ([6.0, -8.0, 1.0, 0.0], [6.0, 4.0, 1.0, 0.0]),
        ([6.0, 1e9, 1.0, 0.0], [6.0, 400.0, 1.0, 0.0]),
        ([6.0, 32.0, 9.0, 0.0], [6.0, 32.0, 1.0, 0.0]),
        ([6.0, 32.0, -1.0, 0.0], [6.0, 32.0, 0.0, 0.0]),
    ] {
        assert!(render(raw) == render(bounded), "{raw:?}");
    }
}

/// How far each pixel's sample moved, read off the two ramps.
fn moves(rig: &Rig, surface: [f32; 4]) -> Vec<[f32; 2]> {
    let [gx, gy] = [grey_x, grey_y].map(|paint| rig.render(paint, neutral(), surface, None));
    pixels()
        .map(|(x, y, _)| {
            [
                f32::from(gx.rgba(x, y)[0]) - x as f32,
                f32::from(gy.rgba(x, y)[0]) - y as f32,
            ]
        })
        .collect()
}

/// Displacement at an offset from the shape centre.
fn at(field: &[[f32; 2]], x: i32, y: i32) -> [f32; 2] {
    let c = SIZE as i32 / 2;
    field[((y + c) * SIZE as i32 + x + c) as usize]
}

/// Offsets that stay clear of the rim, with room for a neighbour up to 16 px further on.
fn interior() -> impl Iterator<Item = (i32, i32)> {
    (-96..80).flat_map(|y| (-96..80).map(move |x| (x, y)))
}

#[test]
fn closed_forms_hold_at_any_angle_scale_and_depth() {
    let rig = Rig::new();
    let light = [-0.48_f32, -0.78, 0.40];
    let norm = light.iter().map(|v| v * v).sum::<f32>().sqrt();
    let [lx, ly, lz] = light.map(|v| v / norm);
    let lit = ResolvedLook {
        rim_light: 0.5,
        ..neutral()
    };
    let flat_grey = rig.render(grey, lit, FLAT, None);
    let mut cases = 0;
    for pattern in [
        GlassPattern::Fluted,
        GlassPattern::Reeded,
        GlassPattern::CrossReeded,
        GlassPattern::Prismatic,
        GlassPattern::Diamond,
    ] {
        for scale in [4.0, 9.0, 33.0, 400.0] {
            for (depth, angle) in [(1.0, 180.0), (0.25, 360.0), (0.9, -37.0), (0.6, 245.0)] {
                cases += 1;
                let surface = gpu(pattern, scale, depth, angle);
                let field = moves(&rig, surface);
                let shade = rig.render(grey, lit, surface, None);
                for (x, y, p) in pixels() {
                    if sdf(p, [HALF; 2], RADIUS) > -BEVEL - 1.0 {
                        continue;
                    }
                    let Some(s) = spec_slope(pattern, p, scale, angle) else {
                        continue;
                    };
                    let case = format!("{pattern:?} scale={scale} angle={angle} at ({x},{y})");
                    let got = field[(y * SIZE + x) as usize];
                    for axis in 0..2 {
                        let want = s[axis] * depth * (scale * 0.5_f32).min(24.0);
                        assert!(
                            (got[axis] - want).abs() <= 1.0,
                            "{case} axis={axis}: moved {} want {want}",
                            got[axis]
                        );
                    }
                    let n = [-s[0] * depth, -s[1] * depth, 1.0];
                    let len = n.iter().map(|v| v * v).sum::<f32>().sqrt();
                    let facing = ((n[0] * lx + n[1] * ly + lz) / len).clamp(0.0, 1.0);
                    let added = 0.35 * 0.5 * depth * (facing.powi(8) - lz.powi(8)) * 255.0;
                    let want = f32::from(flat_grey.rgba(x, y)[0]) + added;
                    let got = f32::from(shade.rgba(x, y)[0]);
                    assert!((got - want).abs() <= 1.0, "{case}: shade {got} want {want}");
                }
            }
        }
    }
    assert_eq!(cases, 80);
}

#[test]
fn unknown_ids_are_flat_and_huge_angles_stay_bounded() {
    let rig = Rig::new();
    let smooth = rig.render(detailed, rich(), FLAT, None);
    for id in [0.4, -1.0, -3.0, 11.0, 100.0, 1e30] {
        let image = rig.render(detailed, rich(), [id, 32.0, 1.0, 0.7], None);
        assert!(image == smooth, "id {id}");
    }
    for id in 1..=10 {
        for angle in [1e9, -1e20, f32::MAX] {
            let surface = [id as f32, 32.0, 1.0, angle];
            let image = rig.render(detailed, rich(), surface, None);
            assert!(image == rig.render(detailed, rich(), surface, None));
            assert_eq!(image.rgba(128, 128)[3], 255, "id {id} angle {angle}");
            for (i, m) in moves(&rig, surface).iter().enumerate() {
                let p = [i as u32 % SIZE, i as u32 / SIZE].map(|v| v as f32 - 127.5);
                if sdf(p, [HALF; 2], RADIUS) <= -BEVEL - 1.0 {
                    assert!(m[0].hypot(m[1]) <= 17.0, "id {id} angle {angle}: {m:?}");
                }
            }
        }
    }
}

#[test]
fn irregular_patterns_do_not_repeat_in_any_quadrant() {
    let rig = Rig::new();
    for pattern in &GlassPattern::ALL[6..] {
        let field = moves(&rig, gpu(*pattern, 32.0, 1.0, 0.0));
        for (x0, y0) in [(-96, -96), (0, -96), (-96, 0), (0, 0)] {
            // A streak cell is 6 times as tall, taller than this view can step over.
            let steps = if *pattern == GlassPattern::Rain {
                &[(32, 0)][..]
            } else {
                &[(32, 0), (0, 32)][..]
            };
            for &(dx, dy) in steps {
                let differing = (y0..y0 + 64)
                    .flat_map(|y| (x0..x0 + 64).map(move |x| (x, y)))
                    .filter(|&(x, y)| {
                        let (a, b) = (at(&field, x, y), at(&field, x + dx, y + dy));
                        (a[0] - b[0]).hypot(a[1] - b[1]) > 1.5
                    })
                    .count();
                assert!(
                    differing > 40,
                    "{pattern:?} quadrant ({x0},{y0}) step ({dx},{dy}): {differing}"
                );
            }
        }
    }
}

#[test]
fn smooth_patterns_have_no_jumps() {
    let rig = Rig::new();
    for pattern in [
        GlassPattern::Pebbled,
        GlassPattern::Rain,
        GlassPattern::Antique,
    ] {
        for angle in [0.0, 30.0] {
            let field = moves(&rig, gpu(pattern, 96.0, 1.0, angle));
            for (x, y) in interior() {
                let here = at(&field, x, y);
                for next in [at(&field, x + 1, y), at(&field, x, y + 1)] {
                    let jump = (here[0] - next[0]).abs().max((here[1] - next[1]).abs());
                    assert!(
                        jump <= 6.0,
                        "{pattern:?} angle={angle} at ({x},{y}): {jump}"
                    );
                }
            }
        }
    }
}

#[test]
fn hammered_dents_are_concave_and_pebbles_convex() {
    let rig = Rig::new();
    // At 96 px cells the slope s = offset moves samples 0.25 px per pixel.
    for (pattern, range, least) in [
        (GlassPattern::Hammered, 0.0..=2.0, 0.70),
        (GlassPattern::Pebbled, -2.0..=0.0, 0.5),
    ] {
        let field = moves(&rig, gpu(pattern, 96.0, 1.0, 0.0));
        let inside = interior()
            .filter(|&(x, y)| range.contains(&(at(&field, x + 4, y)[0] - at(&field, x, y)[0])))
            .count();
        let share = inside as f32 / interior().count() as f32;
        assert!(share > least, "{pattern:?}: {share}");
    }
}

#[test]
fn about_one_cell_in_three_holds_one_small_bubble() {
    let rig = Rig::new();
    let field = moves(&rig, gpu(GlassPattern::Seeded, 16.0, 1.0, 0.0));
    let (mut with_bubble, mut moved_pixels) = (0, 0);
    for cy in -6..6 {
        for cx in -6..6 {
            let moved: Vec<(i32, i32)> = (cy * 16..cy * 16 + 16)
                .flat_map(|y| (cx * 16..cx * 16 + 16).map(move |x| (x, y)))
                .filter(|&(x, y)| at(&field, x, y) != [0.0, 0.0])
                .collect();
            moved_pixels += moved.len();
            if moved.is_empty() {
                continue;
            }
            with_bubble += 1;
            // Radius 0.28 cells is 4.5 px.
            let xs = moved.iter().map(|m| m.0);
            let ys = moved.iter().map(|m| m.1);
            let width = xs.clone().max().unwrap_or(0) - xs.min().unwrap_or(0);
            let height = ys.clone().max().unwrap_or(0) - ys.min().unwrap_or(0);
            assert!(
                width <= 9 && height <= 9,
                "cell ({cx},{cy}): {width}x{height}"
            );
        }
    }
    let cells = with_bubble as f32 / 144.0;
    assert!(
        (0.22..0.45).contains(&cells),
        "cells with a bubble: {cells}"
    );
    let area = moved_pixels as f32 / (192.0 * 192.0);
    assert!((0.015..0.08).contains(&area), "moved area: {area}");
}

#[test]
fn rain_streaks_run_down_the_pane() {
    let rig = Rig::new();
    let field = moves(&rig, gpu(GlassPattern::Rain, 32.0, 1.0, 0.0));
    let mut change = [0.0_f32; 2];
    for (x, y) in interior() {
        let here = at(&field, x, y);
        for (axis, next) in [at(&field, x + 6, y), at(&field, x, y + 6)]
            .iter()
            .enumerate()
        {
            change[axis] += (next[0] - here[0]).hypot(next[1] - here[1]);
        }
    }
    assert!(change[0] > 2.0 * change[1], "{change:?}");
}
