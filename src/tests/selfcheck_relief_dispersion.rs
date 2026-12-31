//! GPU readback checks: red and blue split on the surface relief.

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

type Paint = fn(u32, u32) -> [u8; 3];

fn grey_x(x: u32, _: u32) -> [u8; 3] {
    [x as u8; 3]
}

fn grey_y(_: u32, y: u32) -> [u8; 3] {
    [y as u8; 3]
}

fn grey(_: u32, _: u32) -> [u8; 3] {
    [128; 3]
}

fn black_white(x: u32, _: u32) -> [u8; 3] {
    [if x < SIZE / 2 { 0 } else { 255 }; 3]
}

fn detailed(x: u32, y: u32) -> [u8; 3] {
    let n = (x / 3 * 37 + y / 5 * 91 + (x / 7) * (y / 2) * 13) % 251;
    [n as u8, (n * 3 % 251) as u8, (x ^ y) as u8]
}

/// The output is the sampled backdrop, apart from refraction and dispersion.
fn neutral(refraction: f32, dispersion: f32) -> ResolvedLook {
    ResolvedLook {
        frost: 0.0,
        tint_rgb: [0.0; 3],
        tint_alpha: 0.0,
        refraction,
        dispersion,
        saturation: 1.0,
        rim_light: 0.0,
        grain: 0.0,
        ..LookParams::from_preset(GlassPreset::Liquid).resolve(0.5)
    }
}

fn gpu(pattern: GlassPattern, scale: f32, depth: f32, angle_deg: f32) -> [f32; 4] {
    SurfaceRelief::new(pattern, scale, depth, angle_deg).to_gpu()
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

    /// BGRA pixels of a window that covers a capture painted by `paint`.
    fn render(
        &self,
        paint: Paint,
        look: ResolvedLook,
        surface: [f32; 4],
        bevel: f32,
        lens: Option<GpuLens>,
    ) -> Vec<u8> {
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

    /// Per pixel, how far red, green and blue were moved along x and y.
    fn moves(&self, look: ResolvedLook, surface: [f32; 4], bevel: f32) -> Vec<[[f32; 2]; 3]> {
        let [gx, gy] =
            [grey_x as Paint, grey_y].map(|paint| self.render(paint, look, surface, bevel, None));
        (0..(SIZE * SIZE) as usize)
            .map(|i| {
                let at = [i as u32 % SIZE, i as u32 / SIZE];
                [2, 1, 0].map(|c| {
                    [
                        f32::from(gx[i * 4 + c]) - at[0] as f32,
                        f32::from(gy[i * 4 + c]) - at[1] as f32,
                    ]
                })
            })
            .collect()
    }
}

fn sdf(p: [f32; 2]) -> f32 {
    let q = p.map(|v| v.abs() - (HALF - RADIUS));
    q[0].max(0.0).hypot(q[1].max(0.0)) + q[0].max(q[1]).min(0.0) - RADIUS
}

fn normal(p: [f32; 2]) -> [f32; 2] {
    let gx = sdf([p[0] + 1.0, p[1]]) - sdf([p[0] - 1.0, p[1]]);
    let gy = sdf([p[0], p[1] + 1.0]) - sdf([p[0], p[1] - 1.0]);
    let len = gx.hypot(gy).max(1e-4);
    [gx / len, gy / len]
}

/// Every pixel: index, position and position relative to the shape centre.
fn pixels() -> impl Iterator<Item = (usize, [f32; 2], [f32; 2])> {
    (0..(SIZE * SIZE) as usize).map(|i| {
        let at = [i as u32 % SIZE, i as u32 / SIZE].map(|v| v as f32);
        (i, at, at.map(|v| v + 0.5 - SIZE as f32 / 2.0))
    })
}

/// The length of the rim's shift in px, as the rim spec writes it.
fn rim_shift(edge: f32, refraction: f32, bevel: f32) -> f32 {
    let x = edge.min(0.999);
    let slope = x.powi(3) / (1.0 - x.powi(4)).powf(0.75);
    let cos1 = 1.0 / (1.0 + slope * slope).sqrt();
    let sin1 = slope * cos1;
    let sin2 = sin1 / 1.5;
    let cos2 = (1.0 - sin2 * sin2).sqrt();
    let raw = (sin1 * cos2 - cos1 * sin2) / (cos1 * cos2 + sin1 * sin2);
    let s = (edge / 0.25).clamp(0.0, 1.0);
    let bend = raw / 1.25_f32.sqrt() * s * s * (3.0 - 2.0 * s);
    (bend * refraction * bevel * 1.4).min(24.0)
}

/// The written relief shift of the sawtooth (Fluted) and ridge (Prismatic) patterns.
/// `None` next to a sawtooth jump, where rounding decides the side.
fn relief_shift(
    pattern: GlassPattern,
    p: [f32; 2],
    scale: f32,
    depth: f32,
    angle_deg: f32,
) -> Option<[f32; 2]> {
    let (sin, cos) = angle_deg.to_radians().sin_cos();
    let q = (cos * p[0] + sin * p[1]) / scale;
    let slope = if pattern == GlassPattern::Fluted {
        if (q - q.round()).abs() < 0.002 {
            return None;
        }
        (q - q.floor()) * 2.0 - 1.0
    } else {
        let v = q + 0.25;
        let f = (v - v.floor() - 0.5).abs() - 0.25;
        let s = ((f + 0.03) / 0.06).clamp(0.0, 1.0);
        s * s * (3.0 - 2.0 * s) * 2.0 - 1.0
    };
    let len = slope * depth * (scale * 0.5).min(24.0);
    Some([cos * len, sin * len])
}

#[test]
fn each_channel_scales_rim_and_relief_by_its_own_factor() {
    let rig = Rig::new();
    let mut checked = [0_usize; 2];
    for pattern in [GlassPattern::Fluted, GlassPattern::Prismatic] {
        for (scale, depth, angle, refraction, dispersion, bevel) in [
            (48.0, 1.0, 0.0, 0.0, 1.0, 10.0),
            (48.0, 1.0, 90.0, 1.0, 1.0, 40.0),
            (24.0, 0.6, 30.0, 0.7, 0.6, 30.0),
            (400.0, 1.0, -135.0, 1.0, 0.5, 40.0),
            (18.0, 0.9, 210.0, 0.4, 0.2, 24.0),
        ] {
            let field = rig.moves(
                neutral(refraction, dispersion),
                gpu(pattern, scale, depth, angle),
                bevel,
            );
            for (i, at, p) in pixels() {
                let d = sdf(p);
                let Some(relief) = relief_shift(pattern, p, scale, depth, angle) else {
                    continue;
                };
                if d > -0.8 {
                    continue;
                }
                let edge = (1.0 + d / bevel).clamp(0.0, 1.0);
                let rim = rim_shift(edge, refraction, bevel);
                let n = normal(p);
                for (c, sign) in [-1.0, 0.0, 1.0].into_iter().enumerate() {
                    let rim_k = 1.0 + sign * 0.10 * dispersion * edge * edge;
                    let relief_k = 1.0 + sign * 0.25 * dispersion;
                    let mut want = [0, 1].map(|a| n[a] * rim * rim_k + relief[a] * relief_k);
                    let cap = (want[0].hypot(want[1]) / 24.0).max(1.0);
                    want = want.map(|v| v / cap);
                    for axis in 0..2 {
                        // The capture ends there, so the sample is clamped.
                        if !(1.0..=254.0).contains(&(at[axis] + want[axis])) {
                            continue;
                        }
                        checked[usize::from(edge > 0.0)] += 1;
                        let got = field[i][c][axis];
                        assert!(
                            (got - want[axis]).abs() <= 1.0,
                            "{pattern:?} scale={scale} angle={angle} disp={dispersion} \
                             channel={c} axis={axis} at {at:?}: moved {got} want {}",
                            want[axis]
                        );
                    }
                }
            }
        }
    }
    assert!(checked.iter().all(|&n| n > 100_000), "{checked:?}");
}

#[test]
fn prismatic_preset_shows_colour_in_the_body_of_the_pane() {
    let rig = Rig::new();
    let look = LookParams::from_preset(GlassPreset::Prismatic).resolve(0.5);
    let surface = gpu(GlassPattern::Prismatic, 24.0, 0.60, 0.0);
    let image = rig.render(black_white, look, surface, 10.0, None);
    let most = pixels()
        .filter(|&(_, _, p)| sdf(p) < -11.0)
        .map(|(i, _, _)| image[i * 4].abs_diff(image[i * 4 + 2]))
        .max();
    assert!(most >= Some(40), "largest red-blue difference {most:?}");
}

#[test]
fn flat_grey_stays_grey_under_every_pattern() {
    let rig = Rig::new();
    for pattern in GlassPattern::ALL {
        for (scale, angle) in [(4.0, 0.0), (24.0, 33.0), (400.0, 200.0)] {
            let surface = gpu(pattern, scale, 1.0, angle);
            let image = rig.render(grey, neutral(1.0, 1.0), surface, 24.0, None);
            for (i, _, p) in pixels() {
                if sdf(p) > -0.8 {
                    continue;
                }
                let px = &image[i * 4..i * 4 + 3];
                assert!(
                    px.iter().all(|v| v.abs_diff(128) <= 1),
                    "{pattern:?} scale={scale} at {p:?}: {px:?}"
                );
            }
        }
    }
}

#[test]
fn no_channel_moves_more_than_the_cap() {
    let rig = Rig::new();
    for pattern in GlassPattern::ALL {
        for scale in [4.0, 48.0, 400.0] {
            for angle in [0.0, 45.0, 180.0] {
                let surface = gpu(pattern, scale, 1.0, angle);
                let field = rig.moves(neutral(1.0, 1.0), surface, 40.0);
                for (i, _, p) in pixels() {
                    if sdf(p) > -0.8 {
                        continue;
                    }
                    for (c, m) in field[i].iter().enumerate() {
                        let len = m[0].hypot(m[1]);
                        assert!(
                            len <= 25.0,
                            "{pattern:?} scale={scale} channel={c} at {p:?}: {len}"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn zero_dispersion_moves_all_channels_alike() {
    let rig = Rig::new();
    for pattern in GlassPattern::ALL {
        for (scale, angle) in [(4.0, 0.0), (48.0, 20.0), (400.0, 200.0)] {
            let surface = gpu(pattern, scale, 1.0, angle);
            let field = rig.moves(neutral(1.0, 0.0), surface, 40.0);
            assert!(
                field.iter().all(|m| m[0] == m[1] && m[1] == m[2]),
                "{pattern:?} scale={scale}"
            );
        }
    }
}

#[test]
fn hostile_dispersion_renders_as_its_bounded_value() {
    let rig = Rig::new();
    let preset = LookParams::from_preset(GlassPreset::Prismatic);
    let render = |dispersion| {
        let look = LookParams {
            dispersion,
            ..preset
        };
        rig.render(
            detailed,
            look.resolve(0.5),
            gpu(GlassPattern::Prismatic, 24.0, 0.6, 0.0),
            24.0,
            None,
        )
    };
    for (value, bounded) in [
        (f32::NAN, 0.0),
        (f32::INFINITY, 0.0),
        (f32::NEG_INFINITY, 0.0),
        (-3.0, 0.0),
        (1e30, 1.0),
    ] {
        assert!(render(value) == render(bounded), "dispersion {value}");
    }
}

#[test]
fn every_pattern_splits_its_own_relief_in_the_body() {
    let rig = Rig::new();
    let mut cases = 0;
    let mut split = 0_usize;
    for pattern in GlassPattern::ALL {
        for (scale, depth, angle) in [(48.0, 1.0, 0.0), (37.0, 0.7, 111.0), (400.0, 1.0, -60.0)] {
            let surface = gpu(pattern, scale, depth, angle);
            // Without dispersion every channel reads the relief shift itself.
            let relief = rig.moves(neutral(0.0, 0.0), surface, 10.0);
            for dispersion in [0.2, 0.6, 1.0] {
                cases += 1;
                let field = rig.moves(neutral(0.0, dispersion), surface, 10.0);
                for (i, at, p) in pixels() {
                    if sdf(p) >= -11.0 {
                        continue;
                    }
                    let base = relief[i][1];
                    for (c, sign) in [-1.0, 0.0, 1.0].into_iter().enumerate() {
                        let mut want = base.map(|v| v * (1.0 + sign * 0.25 * dispersion));
                        let cap = (want[0].hypot(want[1]) / 24.0).max(1.0);
                        want = want.map(|v| v / cap);
                        for axis in 0..2 {
                            if !(2.0..=253.0).contains(&(at[axis] + want[axis])) {
                                continue;
                            }
                            let got = field[i][c][axis];
                            // Both readings are whole pixels.
                            assert!(
                                (got - want[axis]).abs() <= 1.7,
                                "{pattern:?} scale={scale} disp={dispersion} channel={c} \
                                 axis={axis} at {at:?}: moved {got} want {}",
                                want[axis]
                            );
                        }
                    }
                    split += usize::from(field[i][0] != field[i][2]);
                }
            }
        }
    }
    assert_eq!(cases, 99);
    assert!(split > 100_000, "{split}");
}

#[test]
fn dispersion_up_to_the_threshold_changes_no_byte() {
    let rig = Rig::new();
    let mut cases = 0;
    for pattern in GlassPattern::ALL {
        for (scale, angle) in [(4.0, 0.0), (24.0, 90.0), (400.0, 225.0)] {
            let surface = gpu(pattern, scale, 1.0, angle);
            let render =
                |dispersion| rig.render(detailed, neutral(0.7, dispersion), surface, 24.0, None);
            let none = render(0.0);
            for dispersion in [f32::MIN_POSITIVE, 0.005, 0.01] {
                cases += 1;
                assert!(
                    render(dispersion) == none,
                    "{pattern:?} scale={scale} dispersion {dispersion}"
                );
            }
            assert!(render(1.0) != none, "{pattern:?} scale={scale}");
        }
    }
    assert_eq!(cases, 99);
}
