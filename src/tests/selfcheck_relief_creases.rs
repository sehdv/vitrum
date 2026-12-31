//! GPU readback checks that the hammered dents and seeded bubbles have no slope jumps.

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
const ANGLES: [f32; 4] = [0.0, 17.0, 30.0, 45.0];
/// The widest taper of the hammered dents, in cells.
const BAND: f32 = 0.12;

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

    /// Renders a capture painted by `paint` (RGB) behind a 220 px glass square; BGRA out.
    fn render(
        &self,
        paint: fn(u32, u32) -> [u8; 3],
        look: ResolvedLook,
        surface: [f32; 4],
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
        let c = SIZE as f32 / 2.0;
        let constants = GlassConstants::build(
            (SIZE, SIZE),
            [0.0, 0.0, 1.0, 1.0],
            ResolvedShape {
                center: [c, c],
                half_size: [110.0; 2],
                corner_radius: 20.0,
                squircle_power: 2.0,
                bevel_width: 10.0,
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

    /// How far each interior pixel's sample moved, read off two linear ramps.
    fn moves(&self, pattern: GlassPattern, scale: f32, angle: f32) -> Field {
        let surface = SurfaceRelief::new(pattern, scale, 1.0, angle).to_gpu();
        let gx = self.render(|x, _| [x as u8; 3], neutral(), surface);
        let gy = self.render(|_, y| [y as u8; 3], neutral(), surface);
        let c = SIZE as i32 / 2;
        Field(
            interior()
                .map(|(x, y)| {
                    let (px, py) = (x + c, y + c);
                    let i = ((py * SIZE as i32 + px) * 4) as usize;
                    [f32::from(gx[i]) - px as f32, f32::from(gy[i]) - py as f32]
                })
                .collect(),
        )
    }
}

/// Offsets from the shape centre that stay clear of the rim.
fn interior() -> impl Iterator<Item = (i32, i32)> {
    (-96..96).flat_map(|y| (-96..96).map(move |x| (x, y)))
}

struct Field(Vec<[f32; 2]>);

impl Field {
    fn at(&self, x: i32, y: i32) -> [f32; 2] {
        self.0[((y + 96) * 192 + x + 96) as usize]
    }

    fn largest(&self) -> f32 {
        self.0.iter().map(|m| m[0].hypot(m[1])).fold(0.0, f32::max)
    }

    /// The largest difference between two neighbouring pixels.
    fn jump(&self) -> f32 {
        interior()
            .filter(|&(x, y)| x < 95 && y < 95)
            .flat_map(|(x, y)| {
                let a = self.at(x, y);
                [self.at(x + 1, y), self.at(x, y + 1)].map(|b| (a[0] - b[0]).hypot(a[1] - b[1]))
            })
            .fold(0.0, f32::max)
    }
}

/// The shader's four cell values, on the CPU.
fn hash(cx: i32, cy: i32) -> [f32; 4] {
    let base = (cx as u32).wrapping_mul(73_856_093) ^ (cy as u32).wrapping_mul(19_349_663);
    [11u32, 5039, 700_001, 90_000_049].map(|salt| {
        let mut v = base.wrapping_add(salt);
        v = (v ^ (v >> 16)).wrapping_mul(2_654_435_769);
        v = (v ^ (v >> 13)).wrapping_mul(1_540_483_477);
        v ^= v >> 16;
        (v >> 8) as f32 / 16_777_216.0
    })
}

/// The pattern-space position of the pixel at offset `(x, y)`.
fn cell_pos(x: i32, y: i32, scale: f32, angle: f32) -> [f32; 2] {
    let (sn, cs) = angle.to_radians().sin_cos();
    let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
    [(cs * px + sn * py) / scale, (cs * py - sn * px) / scale]
}

/// The sample shift of a pattern-space slope, in screen px.
fn shift(slope: [f32; 2], scale: f32, angle: f32) -> [f32; 2] {
    let (sn, cs) = angle.to_radians().sin_cos();
    let k = (scale * 0.5).min(24.0) / slope[0].hypot(slope[1]).max(1.0);
    [
        (cs * slope[0] - sn * slope[1]) * k,
        (sn * slope[0] + cs * slope[1]) * k,
    ]
}

/// The offset from the nearest dent centre, and how much nearer it is than the second.
fn dent(q: [f32; 2]) -> ([f32; 2], f32) {
    let mut found: Vec<([f32; 2], f32)> = (-1..=1)
        .flat_map(|y| (-1..=1).map(move |x| (x, y)))
        .map(|(x, y)| {
            let cell = [q[0].floor() as i32 + x, q[1].floor() as i32 + y];
            let h = hash(cell[0], cell[1]);
            let off = [0, 1].map(|i| q[i] - (cell[i] as f32 + 0.15 + 0.7 * h[i]));
            (off, off[0].hypot(off[1]))
        })
        .collect();
    found.sort_by(|a, b| a.1.total_cmp(&b.1));
    (found[0].0, found[1].1 - found[0].1)
}

/// The specified slope of a seeded pane at `q`.
fn bubble(q: [f32; 2]) -> [f32; 2] {
    let cell = q.map(f32::floor);
    let h = hash(cell[0] as i32, cell[1] as i32);
    let radius = 0.10 + 0.18 * h[1];
    let d = [0, 1].map(|i| q[i] - cell[i] - (radius + (1.0 - 2.0 * radius) * h[2 + i]));
    let len = d[0].hypot(d[1]);
    let r = len / radius;
    if h[0] >= 1.0 / 3.0 || r >= 1.0 || len == 0.0 {
        return [0.0; 2];
    }
    d.map(|v| v / len * (std::f32::consts::PI * r).sin() * radius / 0.28)
}

#[test]
fn neighbouring_pixels_move_nearly_alike() {
    let rig = Rig::new();
    let (mut largest, mut jump) = (0.0_f32, 0.0_f32);
    let mut seeded = 0.0_f32;
    for angle in ANGLES.into_iter().chain([73.0, -37.0, 90.0]) {
        let field = rig.moves(GlassPattern::Hammered, 48.0, angle);
        largest = largest.max(field.largest());
        jump = jump.max(field.jump());
        seeded = seeded.max(rig.moves(GlassPattern::Seeded, 48.0, angle).jump());
    }
    eprintln!(
        "hammered jump {jump} largest {largest} ratio {}",
        jump / largest
    );
    eprintln!("seeded jump {seeded} of 24");
    assert!(largest > 10.0, "hammered barely moves: {largest}");
    assert!(jump < 0.55 * largest, "hammered {jump} of {largest}");
    assert!(seeded < 0.25 * 24.0 + 1.0, "seeded {seeded}");
}

#[test]
fn hammered_fades_only_next_to_a_border() {
    let rig = Rig::new();
    for scale in [4.0, 48.0, 130.0, 400.0] {
        for angle in ANGLES {
            let field = rig.moves(GlassPattern::Hammered, scale, angle);
            let (mut middle, mut border) = (0, 0);
            for (x, y) in interior() {
                let (off, gap) = dent(cell_pos(x, y, scale, angle));
                let full = shift(off, scale, angle);
                let got = field.at(x, y);
                let case = format!("scale={scale} angle={angle} at ({x},{y}) gap={gap}: {got:?}");
                // The part of the full shift that is left.
                let len2 = full[0] * full[0] + full[1] * full[1];
                let kept = (got[0] * full[0] + got[1] * full[1]) / len2.max(1e-6);
                let kept = kept.clamp(0.0, 1.0);
                for axis in 0..2 {
                    assert!((got[axis] - full[axis] * kept).abs() <= 1.0, "{case}");
                    if gap >= BAND {
                        assert!(
                            (got[axis] - full[axis]).abs() <= 1.0,
                            "{case} want {full:?}"
                        );
                    }
                    if gap < 0.004 {
                        assert!(got[axis].abs() <= 1.0, "{case}");
                    }
                }
                middle += u32::from(gap >= BAND);
                border += u32::from(gap < 0.004);
            }
            assert!(middle > 0, "scale={scale} angle={angle}");
            assert!(border > 0 || scale > 200.0, "scale={scale} angle={angle}");
        }
    }
}

#[test]
fn seeded_bubbles_bend_with_their_radius_and_end_at_zero() {
    let rig = Rig::new();
    for scale in [4.0, 16.0, 48.0, 130.0, 400.0] {
        for angle in ANGLES.into_iter().chain([200.0]) {
            let field = rig.moves(GlassPattern::Seeded, scale, angle);
            for (x, y) in interior() {
                let slope = bubble(cell_pos(x, y, scale, angle));
                let want = shift(slope, scale, angle);
                let got = field.at(x, y);
                for axis in 0..2 {
                    let off = (got[axis] - want[axis]).abs();
                    let flat = slope == [0.0; 2] && got[axis] != 0.0;
                    assert!(
                        off <= 1.0 && !flat,
                        "scale={scale} angle={angle} at ({x},{y}): {got:?} want {want:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn no_scale_or_angle_brings_a_seam_back() {
    let rig = Rig::new();
    let mut cases = 0;
    // Up to 48 px cells a seam is as many px wide at every scale, and above it narrower.
    for scale in [
        4.0, 9.0, 12.0, 16.0, 24.0, 33.0, 48.0, 64.0, 96.0, 200.0, 400.0,
    ] {
        for step in 0..24 {
            let angle = step as f32 * 15.0 + 4.0;
            let hammered = rig.moves(GlassPattern::Hammered, scale, angle);
            let seeded = rig.moves(GlassPattern::Seeded, scale, angle).jump();
            let jump = hammered.jump();
            let case = format!("scale={scale} angle={angle}");
            assert!(jump < 0.55 * 24.0, "{case}: hammered {jump}");
            if scale == 48.0 {
                let largest = hammered.largest();
                assert!(jump < 0.55 * largest, "{case}: {jump} of {largest}");
            }
            assert!(seeded < 0.25 * 24.0 + 1.0, "{case}: seeded {seeded}");
            cases += 1;
        }
    }
    assert_eq!(cases, 264);
}

#[test]
fn a_pixel_on_a_bubble_centre_does_not_move() {
    let rig = Rig::new();
    let mut cases = 0;
    let cells = (-3..3).flat_map(|y| (-3..3).map(move |x| (x, y)));
    for (cx, cy) in cells {
        let h = hash(cx, cy);
        if h[0] >= 1.0 / 3.0 {
            continue;
        }
        let radius = 0.10 + 0.18 * h[1];
        let centre = [cx, cy].map(|v| v as f32);
        let centre = [0, 1].map(|i| centre[i] + radius + (1.0 - 2.0 * radius) * h[2 + i]);
        // The scale and angle that put the pixel at (x, y) exactly on this centre.
        for (x, y) in [(40, 8), (-8, 56), (-64, -24), (16, -72)] {
            let p = [x as f32 + 0.5, y as f32 + 0.5];
            let scale = p[0].hypot(p[1]) / centre[0].hypot(centre[1]);
            if !(4.0..=400.0).contains(&scale) {
                continue;
            }
            let angle = (p[1].atan2(p[0]) - centre[1].atan2(centre[0])).to_degrees();
            let got = rig.moves(GlassPattern::Seeded, scale, angle).at(x, y);
            assert!(
                got[0].abs() <= 1.0 && got[1].abs() <= 1.0,
                "cell ({cx},{cy}) scale={scale} angle={angle}: {got:?}"
            );
            cases += 1;
        }
    }
    assert!(cases >= 20, "{cases} centres");
}
