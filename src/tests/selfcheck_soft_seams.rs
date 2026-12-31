//! GPU readback checks that the wider hammered taper softens the seams and changes nothing else.

use super::*;
use crate::d3d::D3dContext;
use crate::look::{GlassPreset, LookParams};
use crate::surface::{GlassPattern, SurfaceRelief};
use crate::types::TextureRegion;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE, D3D11_SUBRESOURCE_DATA,
    D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT, ID3D11ShaderResourceView,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};

const SIZE: u32 = 256;
/// The taper of the hammered dents, in cells.
const WIDTH: f32 = 0.24;
/// The hammered line of the shader, and the same line with the old width.
const NEW: &str = "return nearest * taper(0.24, d2 - d1);";
const OLD: &str = "return nearest * smoothstep(0.0, 0.12, d2 - d1);";

/// The sampled backdrop alone: no frost, light, tint or dispersion.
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

/// Offsets from the shape centre that stay clear of the rim.
fn interior() -> impl Iterator<Item = (i32, i32)> {
    (-96..96).flat_map(|y| (-96..96).map(move |x| (x, y)))
}

/// The index of the pixel at offset `(x, y)` from the centre.
fn index(x: i32, y: i32) -> usize {
    let c = SIZE as i32 / 2;
    ((y + c) * SIZE as i32 + x + c) as usize
}

struct Rig {
    ctx: D3dContext,
    new: GlassPipeline,
    old: GlassPipeline,
}

impl Rig {
    fn new() -> Self {
        assert_eq!(VITRUM_GLASS_PS_HLSL.matches(NEW).count(), 1, "line moved");
        let control = VITRUM_GLASS_PS_HLSL.replace(NEW, OLD);
        let ctx = D3dContext::new().expect("D3D11 device");
        let new = GlassPipeline::new(&ctx.device).expect("pipeline");
        let mut old = GlassPipeline::new(&ctx.device).expect("pipeline");
        old.ps = create_pixel_shader(&ctx.device, &control, "ps_glass").expect("control");
        Self { ctx, new, old }
    }

    fn texture(&self, paint: fn(u32, u32) -> [u8; 3]) -> ID3D11ShaderResourceView {
        let mut data = Vec::new();
        for y in 0..SIZE {
            for x in 0..SIZE {
                let [r, g, b] = paint(x, y);
                data.extend_from_slice(&[b, g, r, 255]);
            }
        }
        let desc = desc(D3D11_BIND_SHADER_RESOURCE.0 as u32);
        let init = D3D11_SUBRESOURCE_DATA {
            pSysMem: data.as_ptr().cast(),
            SysMemPitch: SIZE * 4,
            SysMemSlicePitch: 0,
        };
        let (mut texture, mut srv) = (None, None);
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

    /// BGRA pixels of a 220 px glass square over `paint`, with a white blurred image.
    fn render(
        &self,
        pipeline: &GlassPipeline,
        paint: fn(u32, u32) -> [u8; 3],
        look: ResolvedLook,
        surface: [f32; 4],
    ) -> Vec<u8> {
        let sharp = self.texture(paint);
        let blurred = self.texture(|_, _| [255; 3]);
        let desc = desc(D3D11_BIND_RENDER_TARGET.0 as u32);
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

    /// Where every pixel's sample moved, read off two linear ramps.
    fn moves(&self, pipeline: &GlassPipeline, surface: [f32; 4]) -> Vec<[f32; 2]> {
        let gx = self.render(pipeline, |x, _| [x as u8; 3], neutral(), surface);
        let gy = self.render(pipeline, |_, y| [y as u8; 3], neutral(), surface);
        (0..(SIZE * SIZE) as usize)
            .map(|i| {
                [
                    f32::from(gx[i * 4]) - (i as u32 % SIZE) as f32,
                    f32::from(gy[i * 4]) - (i as u32 / SIZE) as f32,
                ]
            })
            .collect()
    }
}

fn desc(bind: u32) -> D3D11_TEXTURE2D_DESC {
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

/// The largest difference between the shifts of two neighbouring pixels.
fn largest_step(field: &[[f32; 2]]) -> f32 {
    interior()
        .filter(|&(x, y)| x < 95 && y < 95)
        .flat_map(|(x, y)| {
            let a = field[index(x, y)];
            [index(x + 1, y), index(x, y + 1)]
                .map(|i| (a[0] - field[i][0]).hypot(a[1] - field[i][1]))
        })
        .fold(0.0, f32::max)
}

/// The offset from the nearest dent centre in cells, and how much nearer it is than the second,
/// as the shader finds them.
fn dent(x: i32, y: i32, scale: f32, angle: f32) -> ([f32; 2], f32) {
    let (sn, cs) = angle.to_radians().sin_cos();
    let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
    let q = [(cs * px + sn * py) / scale, (cs * py - sn * px) / scale];
    let mut found: Vec<(f32, [f32; 2])> = (-1..=1)
        .flat_map(|dy| (-1..=1).map(move |dx| (dx, dy)))
        .map(|(dx, dy)| {
            let cell = [q[0].floor() as i32 + dx, q[1].floor() as i32 + dy];
            let base = (cell[0] as u32).wrapping_mul(73_856_093)
                ^ (cell[1] as u32).wrapping_mul(19_349_663);
            let off = [(0, 11u32), (1, 5039)].map(|(i, salt)| {
                let mut v = base.wrapping_add(salt);
                v = (v ^ (v >> 16)).wrapping_mul(2_654_435_769);
                v = (v ^ (v >> 13)).wrapping_mul(1_540_483_477);
                v ^= v >> 16;
                let h = (v >> 8) as f32 / 16_777_216.0;
                q[i] - (cell[i] as f32 + 0.15 + 0.7 * h)
            });
            (off[0].hypot(off[1]), off)
        })
        .collect();
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    (found[0].1, found[1].0 - found[0].0)
}

/// The sample shift of a hammered pane whose dents taper over `WIDTH` cells.
fn model(x: i32, y: i32, scale: f32, depth: f32, angle: f32) -> [f32; 2] {
    let (off, gap) = dent(x, y, scale, angle);
    let t = (gap / WIDTH).clamp(0.0, 1.0);
    let s = off.map(|v| v * t * t * (3.0 - 2.0 * t));
    let k = depth * (scale * 0.5).min(24.0) / s[0].hypot(s[1]).max(1.0);
    let (sn, cs) = angle.to_radians().sin_cos();
    [(cs * s[0] - sn * s[1]) * k, (sn * s[0] + cs * s[1]) * k]
}

#[test]
fn the_largest_step_across_the_seams_is_lower() {
    let rig = Rig::new();
    for angle in (0..24).map(|i| i as f32 * 15.0).chain([17.0, -60.0]) {
        // The numbers of the `hammered` preset.
        let surface = SurfaceRelief::new(GlassPattern::Hammered, 36.0, 0.60, angle).to_gpu();
        let [new, old] = [&rig.new, &rig.old].map(|p| largest_step(&rig.moves(p, surface)));
        println!("angle {angle}: largest step {old} -> {new}");
        assert!(new < old, "angle {angle}: {old} -> {new}");
    }
}

/// Away from the preset too: at no scale, depth or angle may a seam get harder than before.
#[test]
fn no_scale_or_depth_gets_a_larger_step_than_before() {
    let rig = Rig::new();
    let mut cases = 0;
    for scale in [4.0, 9.0, 16.0, 24.0, 33.0, 48.0, 64.0, 96.0, 130.0, 400.0] {
        for depth in [0.05, 0.25, 0.6, 1.0] {
            for angle in [0.0, 17.0, 45.0, 90.0, -37.0, 200.0] {
                let surface =
                    SurfaceRelief::new(GlassPattern::Hammered, scale, depth, angle).to_gpu();
                let [new, old] = [&rig.new, &rig.old].map(|p| largest_step(&rig.moves(p, surface)));
                assert!(
                    new <= old,
                    "scale={scale} depth={depth} angle={angle}: {old} -> {new}"
                );
                cases += 1;
            }
        }
    }
    assert_eq!(cases, 240);
}

#[test]
fn hammered_middles_stay_as_they_were() {
    let rig = Rig::new();
    for scale in [4.0, 9.0, 36.0, 96.0, 130.0, 400.0] {
        let mut changed = 0;
        for (depth, angle) in [(0.6, 0.0), (1.0, 17.0), (0.25, 45.0), (1.0, 200.0)] {
            let surface = SurfaceRelief::new(GlassPattern::Hammered, scale, depth, angle).to_gpu();
            let [new, old] = [&rig.new, &rig.old].map(|p| rig.moves(p, surface));
            let mut middle = 0;
            for (x, y) in interior() {
                let i = index(x, y);
                // The margin covers the rounding between the two float paths.
                if dent(x, y, scale, angle).1 >= WIDTH + 0.001 {
                    middle += 1;
                    assert_eq!(new[i], old[i], "scale={scale} angle={angle} at ({x},{y})");
                } else {
                    changed += u32::from(new[i] != old[i]);
                }
            }
            assert!(middle > 0, "scale={scale} angle={angle}");
        }
        // Below one px of shift, a 4 px cell cannot show the difference everywhere.
        assert!(
            changed > 0 || scale < 36.0,
            "scale={scale}: nothing changed"
        );
    }
}

/// A compiler that gets the constant wrong passes every comparison of two shaders, so this one
/// compares with the CPU: `smoothstep` is compiled wrong at 0.20 and 0.25.
#[test]
fn hammered_renders_the_taper_as_written() {
    let rig = Rig::new();
    let mut cases = 0;
    for scale in [4.0, 9.0, 33.0, 36.0, 48.0, 96.0, 130.0, 400.0] {
        for (depth, angle) in [
            (1.0, 0.0),
            (0.6, 17.0),
            (1.0, 45.0),
            (0.25, -60.0),
            (1.0, 200.0),
        ] {
            let surface = SurfaceRelief::new(GlassPattern::Hammered, scale, depth, angle).to_gpu();
            let field = rig.moves(&rig.new, surface);
            for (x, y) in interior() {
                let (got, want) = (field[index(x, y)], model(x, y, scale, depth, angle));
                assert!(
                    (got[0] - want[0]).abs() <= 1.0 && (got[1] - want[1]).abs() <= 1.0,
                    "scale={scale} depth={depth} angle={angle} at ({x},{y}): {got:?} want {want:?}"
                );
            }
            cases += 1;
        }
    }
    assert_eq!(cases, 40);
}

/// Uneven blocks, so every shift changes what is seen.
fn detailed(x: u32, y: u32) -> [u8; 3] {
    let n = (x / 3 * 37 + y / 5 * 91 + (x / 7) * (y / 2) * 13) % 251;
    [n as u8, (n * 3 % 251) as u8, (x ^ y) as u8]
}

#[test]
fn every_other_pattern_keeps_every_pixel() {
    let rig = Rig::new();
    // Every optical effect at once, the fold included.
    let look = ResolvedLook {
        refraction: 1.0,
        dispersion: 1.0,
        rim_light: 1.0,
        ..LookParams::from_preset(GlassPreset::Frosted).resolve(0.5)
    };
    let mut cases = 0;
    for pattern in GlassPattern::ALL {
        if pattern == GlassPattern::Hammered {
            continue;
        }
        for (scale, depth, angle) in [
            (4.0, 1.0, 0.0),
            (14.0, 0.65, 90.0),
            (36.0, 0.6, 33.0),
            (48.0, 1.0, -60.0),
            (400.0, 1.0, 200.0),
            (32.0, 1.0, f32::MAX),
        ] {
            let surface = SurfaceRelief::new(pattern, scale, depth, angle).to_gpu();
            let [new, old] = [&rig.new, &rig.old].map(|p| rig.render(p, detailed, look, surface));
            assert!(new == old, "{pattern:?} scale={scale} angle={angle}");
            cases += 1;
        }
    }
    assert_eq!(cases, 10 * 6);
    let flat = SurfaceRelief::new(GlassPattern::Hammered, 36.0, 0.0, 0.0).to_gpu();
    let [new, old] = [&rig.new, &rig.old].map(|p| rig.render(p, detailed, look, flat));
    assert!(new == old, "hammered at no depth");
}
