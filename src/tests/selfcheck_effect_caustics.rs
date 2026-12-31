//! The water light of the glass shader, read back from the GPU and compared with a CPU copy of
//! the written formula.

use super::*;
use crate::d3d::D3dContext;
use crate::effects::{EffectClock, GlassEffects};
use crate::look::ResolvedLook;
use crate::types::TextureRegion;
use std::f32::consts::TAU;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE, D3D11_SUBRESOURCE_DATA,
    D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};

/// The side of every scene but the large one.
const SIZE: u32 = 256;
/// A centred pane with circular corners.
const PANE: ResolvedShape = ResolvedShape {
    center: [128.0, 128.0],
    half_size: [112.0, 112.0],
    corner_radius: 40.0,
    squircle_power: 2.0,
    bevel_width: 32.0,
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

#[derive(Clone, Copy)]
struct Scene {
    look: ResolvedLook,
    presence: f32,
    shape: ResolvedShape,
    surface: [f32; 4],
    shadow: f32,
    lens: bool,
    /// One grey everywhere, or noise.
    grey: Option<u8>,
    size: u32,
}

impl Scene {
    fn grey(grey: u8) -> Self {
        Self {
            look: NEUTRAL,
            presence: 1.0,
            shape: PANE,
            surface: [0.0; 4],
            shadow: 0.0,
            lens: false,
            grey: Some(grey),
            size: SIZE,
        }
    }
}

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

    /// Draws `scene` with whatever effects the pipeline holds; BGRA.
    fn draw(&self, scene: Scene) -> Vec<u8> {
        let size = scene.size;
        let pixels: Vec<u8> = (0..size * size)
            .flat_map(|i| {
                let [b, g, r, _] = i.wrapping_mul(2_654_435_761).to_le_bytes();
                match scene.grey {
                    Some(v) => [v, v, v, 255],
                    None => [b ^ r, g, r, 255],
                }
            })
            .collect();
        let desc = D3D11_TEXTURE2D_DESC {
            Width: size,
            Height: size,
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
            SysMemPitch: size * 4,
            SysMemSlicePitch: 0,
        };
        let (mut src, mut srv, mut dst, mut rtv) = (None, None, None, None);
        let device = &self.ctx.device;
        // SAFETY: `pixels` holds size * size BGRA texels and each view matches the bind flag.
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
        let centre = size as f32 / 2.0;
        let mut lenses = [GpuLens::default(); MAX_LENSES];
        lenses[0] = GpuLens {
            rect: [centre, centre, 48.0, 32.0],
            params: [32.0, 1.0, 1.0, 0.0],
            tint: [0.0; 4],
        };
        let constants = GlassConstants::build(
            (size, size),
            [0.0, 0.0, 1.0, 1.0],
            scene.shape,
            DropShadow {
                opacity: scene.shadow,
                blur_px: 12.0,
                offset_y_px: 4.0,
            },
            scene.look,
            lenses,
            u32::from(scene.lens),
            None,
            0.0,
            0.0,
        )
        .with_surface(scene.surface)
        .with_liquid(GpuLiquid {
            params: [0.0, 0.0, 4.0, scene.presence],
            ..GpuLiquid::default()
        });
        self.pipeline
            .draw(
                &self.ctx.context,
                &rtv.expect("target view"),
                &srv,
                &srv,
                (size, size),
                &constants,
            )
            .expect("draw");
        self.ctx
            .readback_region_bgra(
                &dst.expect("target"),
                TextureRegion {
                    x: 0,
                    y: 0,
                    width: size,
                    height: size,
                },
            )
            .expect("readback")
    }

    /// Draws with `film` = `[strength, nm, variation, phase]` and water light.
    fn lit(&self, scene: Scene, film: [f32; 4], caustics: f32, scale: f32) -> Vec<u8> {
        let effects = GpuEffects {
            film,
            light: [caustics, scale, 0.0, 0.0],
        };
        self.pipeline
            .set_effects(&self.ctx.context, &effects)
            .expect("set");
        self.draw(scene)
    }

    /// Water light alone, at `phase`.
    fn water(&self, scene: Scene, caustics: f32, scale: f32, phase: f32) -> Vec<u8> {
        self.lit(scene, [0.0, 420.0, 0.35, phase], caustics, scale)
    }
}

/// Position from the pane's centre and signed distance to its edge.
fn pane(x: u32, y: u32, shape: ResolvedShape) -> ([f32; 2], f32) {
    let at = [x, y].map(|v| v as f32 + 0.5);
    let p = [0, 1].map(|a| at[a] - shape.center[a]);
    let radius = shape.corner_radius;
    let q = [0, 1].map(|a| p[a].abs() - (shape.half_size[a] - radius));
    let [ox, oy] = q.map(|v| v.max(0.0));
    let power = shape.squircle_power;
    let outside = if power == 2.0 {
        ox.hypot(oy)
    } else {
        (ox.powf(power) + oy.powf(power)).powf(1.0 / power)
    };
    (p, outside + q[0].max(q[1]).min(0.0) - radius)
}

/// Every pixel well inside the pane, as `(x, y, byte offset, position, edge_t)`.
fn inside(
    size: u32,
    shape: ResolvedShape,
) -> impl Iterator<Item = (u32, u32, usize, [f32; 2], f32)> {
    (0..size * size).filter_map(move |i| {
        let (x, y) = (i % size, i / size);
        let (p, d) = pane(x, y, shape);
        let edge = (1.0 + d / shape.bevel_width.max(1.0)).clamp(0.0, 1.0);
        (d < -0.8).then_some((x, y, i as usize * 4, p, edge))
    })
}

/// The mean of the light over a large area and several phases.
const MEAN: f32 = 0.104;

/// The shader's hash of an integer cell.
fn hash(x: i32, y: i32) -> [f32; 3] {
    let v = (x as u32).wrapping_mul(73_856_093) ^ (y as u32).wrapping_mul(19_349_663);
    [11_u32, 5039, 700_001].map(|add| {
        let mut v = v.wrapping_add(add);
        v = (v ^ (v >> 16)).wrapping_mul(2_654_435_769);
        v = (v ^ (v >> 13)).wrapping_mul(1_540_483_477);
        ((v ^ (v >> 16)) >> 8) as f32 / 16_777_216.0
    })
}

/// The light at `[qx, qy]`, in cells: it lies on the borders between moving cells.
fn light([qx, qy]: [f32; 2], phase: f32) -> f32 {
    let wave = |turns: f32, angle: f32| (TAU * turns + angle).sin();
    let x =
        qx + 0.12 * wave(qy * 0.55 + 0.13, phase) + 0.06 * wave(qy * 1.1 - qx * 0.4, -2.0 * phase);
    let y =
        qy + 0.12 * wave(qx * 0.5 + 0.41, -phase) + 0.06 * wave(qx * 1.2 + qy * 0.3, 2.0 * phase);
    let (cx, cy) = (x.floor() as i32, y.floor() as i32);
    let (mut sum, mut most) = (0.0_f32, 0.0_f32);
    for k in 0..9 {
        let (i, j) = (cx + k % 3 - 1, cy + k / 3 - 1);
        let h = hash(i, j);
        let way = if h[2] < 0.5 { phase } else { -phase };
        let px = i as f32 + 0.5 + 0.4 * wave(h[0], way);
        let py = j as f32 + 0.5 + 0.4 * wave(h[1], way + 1.3);
        let e = (-16.0 * (x - px).hypot(y - py)).exp();
        sum += e;
        most = most.max(e);
    }
    (1.5 * (1.0 - most / sum)).powf(1.6)
}

/// `g` at `p` from the pane's centre.
fn gain(p: [f32; 2], scale: f32, phase: f32) -> f32 {
    light(p.map(|v| v / scale), phase) - MEAN
}

/// `got` is `base`, the same scene without water light, lit as the formula says.
fn assert_formula(got: &[u8], base: &[u8], scene: Scene, caustics: f32, scale: f32, phase: f32) {
    let s = caustics * scene.presence;
    let mut compared = 0;
    for (x, y, i, p, _) in inside(scene.size, scene.shape) {
        let g = gain(p, scale, phase);
        for c in 0..3 {
            let lit = f32::from(base[i + c]) * (1.0 + 0.9 * s * g) + 255.0 * 0.1 * s * g.max(0.0);
            let want = lit.clamp(0.0, 255.0);
            assert!(
                (f32::from(got[i + c]) - want).abs() <= 2.0,
                "caustics {caustics} scale {scale} phase {phase} channel {c} at ({x},{y}): \
                 got {} want {want}",
                got[i + c]
            );
        }
        assert_eq!(got[i + 3], base[i + 3]);
        compared += 1;
    }
    assert!(compared > 4000, "only {compared} pixels");
}

/// Untouched sharp glass with a pane over nearly the whole of a large window.
fn large() -> Scene {
    Scene {
        size: 1024,
        shape: ResolvedShape {
            center: [512.0, 512.0],
            half_size: [500.0, 500.0],
            ..PANE
        },
        ..Scene::grey(128)
    }
}

/// The mean of the first channel over the pane.
fn mean(pixels: &[u8], scene: Scene) -> f64 {
    let (mut sum, mut n) = (0.0, 0.0);
    for (_, _, i, _, _) in inside(scene.size, scene.shape) {
        sum += f64::from(pixels[i]);
        n += 1.0;
    }
    sum / n
}

#[test]
fn no_water_light_or_no_presence_changes_no_bit() {
    let busy = Scene {
        look: ResolvedLook {
            frost: 0.5,
            tint_rgb: [0.2, 0.5, 0.9],
            tint_alpha: 0.3,
            refraction: 0.8,
            dispersion: 0.6,
            rim_light: 1.0,
            grain: 0.05,
            ..NEUTRAL
        },
        shadow: 0.5,
        lens: true,
        grey: None,
        ..Scene::grey(0)
    };
    for scene in [Scene::grey(0), Scene::grey(255), busy] {
        let gpu = Gpu::new();
        let before = gpu.draw(scene);
        for off in [0.0, -0.0, -1.0, f32::NEG_INFINITY, f32::NAN] {
            for scale in [140.0, 0.0, f32::NAN] {
                assert!(gpu.water(scene, off, scale, 2.0) == before, "{off} {scale}");
            }
        }
        let gone = Scene {
            presence: 0.0,
            ..scene
        };
        let before = gpu.water(gone, 0.0, 140.0, 0.0);
        assert!(gpu.water(gone, 1.0, 140.0, 1.0) == before);
    }
}

#[test]
fn every_pane_pixel_follows_the_formula() {
    let gpu = Gpu::new();
    let squircle = ResolvedShape {
        center: [90.0, 150.0],
        half_size: [80.0, 50.0],
        corner_radius: 12.0,
        squircle_power: 4.5,
        bevel_width: 14.0,
    };
    for shape in [PANE, squircle] {
        for grey in [0, 128, 255] {
            for (caustics, presence) in [(1.0, 1.0), (0.45, 1.0), (1.0, 0.5)] {
                let scene = Scene {
                    shape,
                    presence,
                    ..Scene::grey(grey)
                };
                let base = gpu.water(scene, 0.0, 140.0, 0.0);
                for (scale, phase) in [(140.0, 0.0), (24.0, 1.3), (60.0, 4.0), (800.0, 5.9)] {
                    let got = gpu.water(scene, caustics, scale, phase);
                    assert_formula(&got, &base, scene, caustics, scale, phase);
                }
            }
        }
    }
}

#[test]
fn full_strength_keeps_mid_grey_within_a_tenth_at_any_scale() {
    let gpu = Gpu::new();
    let scene = large();
    let off = mean(&gpu.water(scene, 0.0, 140.0, 0.0), scene);
    for scale in [24.0, 140.0, 800.0] {
        for k in 0..4_u8 {
            let phase = TAU * f32::from(k) / 4.0;
            let change = mean(&gpu.water(scene, 1.0, scale, phase), scene) / off - 1.0;
            assert!(change.abs() <= 0.1, "scale {scale} phase {phase}: {change}");
        }
    }
}

/// The size of the largest 4-connected area of `set`, `side` pixels wide.
fn largest_area(mut set: Vec<bool>, side: usize) -> usize {
    let (mut largest, mut todo) = (0, Vec::new());
    for start in 0..set.len() {
        if !std::mem::take(&mut set[start]) {
            continue;
        }
        let mut size = 0;
        todo.push(start);
        while let Some(at) = todo.pop() {
            size += 1;
            let left = (at % side > 0).then(|| at - 1);
            let right = (at % side + 1 < side).then_some(at + 1);
            for next in [left, right, at.checked_sub(side), Some(at + side)]
                .into_iter()
                .flatten()
            {
                if set.get(next) == Some(&true) {
                    set[next] = false;
                    todo.push(next);
                }
            }
        }
        largest = largest.max(size);
    }
    largest
}

#[test]
fn the_bright_lines_are_a_minority_that_hangs_together() {
    let gpu = Gpu::new();
    let scene = large();
    let side = scene.size as usize;
    let pane: Vec<_> = inside(scene.size, scene.shape).collect();
    for k in 0..8_u8 {
        let phase = TAU * f32::from(k) / 8.0;
        let got = gpu.water(scene, 0.6, 140.0, phase);
        let top = pane
            .iter()
            .map(|&(_, _, i, _, _)| got[i])
            .max()
            .expect("pane");
        // Brighter than a quarter of the largest gain.
        let cut = 128 + (top - 128) / 4;
        let mut bright = vec![false; side * side];
        for &(_, _, i, _, _) in &pane {
            bright[i / 4] = got[i] > cut;
        }
        let count = bright.iter().filter(|&&b| b).count();
        let share = count as f64 / pane.len() as f64;
        let joined = largest_area(bright, side) as f64 / count as f64;
        assert!(top > 190, "phase {phase}: top {top}");
        assert!(
            (0.05..0.2).contains(&share),
            "phase {phase}: bright {share}"
        );
        assert!(joined > 0.8, "phase {phase}: joined {joined}");
    }
}

#[test]
fn the_phase_loop_has_no_seam_and_the_water_moves() {
    let gpu = Gpu::new();
    let last = f32::from_bits(TAU.to_bits() - 1);
    for scale in [24.0, 140.0, 800.0] {
        for scene in [Scene::grey(128), Scene::grey(255)] {
            let first = gpu.water(scene, 1.0, scale, 0.0);
            let end = gpu.water(scene, 1.0, scale, last);
            let worst = first.iter().zip(&end).map(|(a, b)| a.abs_diff(*b)).max();
            assert!(worst <= Some(1), "scale {scale}: {worst:?}");
        }
        let scene = Scene::grey(128);
        assert!(gpu.water(scene, 1.0, scale, 0.0) != gpu.water(scene, 1.0, scale, 2.0));
    }
}

#[test]
fn the_water_light_stays_under_lenses_and_inside_the_pane() {
    let gpu = Gpu::new();
    let scene = Scene {
        shadow: 0.7,
        lens: true,
        grey: None,
        ..Scene::grey(0)
    };
    let off = gpu.water(scene, 0.0, 140.0, 1.0);
    let on = gpu.water(scene, 1.0, 140.0, 1.0);
    let (mut lens, mut outside) = (0, 0);
    for i in 0..SIZE * SIZE {
        let (p, d) = pane(i % SIZE, i / SIZE, PANE);
        let at = i as usize * 4;
        // The lens is a capsule of half size 48 x 32.
        let under_lens = (p[0].abs() - 16.0).max(0.0).hypot(p[1]) < 31.0;
        if under_lens || d > 0.8 {
            assert_eq!(on[at..at + 4], off[at..at + 4], "at {p:?}");
            lens += u32::from(under_lens);
            outside += u32::from(!under_lens);
        }
        assert_eq!(on[at + 3], off[at + 3], "alpha at {p:?}");
    }
    assert!(lens > 4000 && outside > 10000, "{lens} {outside}");
    assert!(on != off);
}

#[test]
fn the_film_lies_over_the_water_light() {
    let gpu = Gpu::new();
    for grey in [0, 128, 255] {
        let scene = Scene::grey(grey);
        let under = gpu.water(scene, 1.0, 140.0, 0.0);
        for nm in [180.0_f32, 420.0, 900.0] {
            let both = gpu.lit(scene, [1.0, nm, 0.0, 0.0], 1.0, 140.0);
            for (x, y, i, _, edge) in inside(SIZE, PANE) {
                let sin_t = 0.9 * edge / 1.33;
                let cos_t = (1.0 - sin_t * sin_t).sqrt();
                for (c, lambda) in [465.0, 532.0, 630.0].into_iter().enumerate() {
                    let r = (TAU * 1.33 * nm * cos_t / lambda).sin().powi(2);
                    let from = f32::from(under[i + c]);
                    let want = from + (0.75 * 255.0 - from) * (0.18 + 0.62 * edge * edge) * r;
                    assert!(
                        (f32::from(both[i + c]) - want).abs() <= 1.5,
                        "grey {grey} nm {nm} at ({x},{y}): got {} want {want}",
                        both[i + c]
                    );
                }
            }
        }
    }
}

#[test]
fn at_any_phase_mid_grey_keeps_its_mean_and_has_no_step_or_dot() {
    let gpu = Gpu::new();
    let scene = large();
    let side = scene.size as usize;
    let off = gpu.water(scene, 0.0, 140.0, 0.0);
    // Found once: the pane is the same at every phase.
    let pane: Vec<_> = inside(scene.size, scene.shape).collect();
    let mut phases = 0;
    for k in 0..16_u8 {
        let phase = TAU * f32::from(k) / 16.0;
        let got = gpu.water(scene, 0.6, 140.0, phase);
        let (mut sum, mut was) = (0.0, 0.0);
        for &(x, y, i, p, _) in &pane {
            sum += f64::from(got[i]);
            was += f64::from(off[i]);
            if p.iter().any(|v| v.abs() > 440.0) {
                continue;
            }
            let (x, y) = (x as usize, y as usize);
            let at = |x: usize, y: usize| got[(y * side + x) * 4];
            let v = at(x, y);
            let step = v.abs_diff(at(x + 1, y)).max(v.abs_diff(at(x, y + 1)));
            assert!(step <= 24, "phase {phase} at ({x},{y}): step {step}");
            let around: [u8; 8] = std::array::from_fn(|k| {
                let k = if k < 4 { k } else { k + 1 };
                at(x + k % 3 - 1, y + k / 3 - 1)
            });
            let low = *around.iter().min().expect("neighbours");
            let high = *around.iter().max().expect("neighbours");
            assert!(
                v <= high.saturating_add(8) && v >= low.saturating_sub(8),
                "a dot at ({x},{y}), phase {phase}: {v} among {around:?}"
            );
        }
        let change = sum / was - 1.0;
        assert!(change.abs() <= 0.04, "phase {phase}: mean {change}");
        phases += 1;
    }
    assert_eq!(phases, 16);
}

#[test]
fn odd_scenes_follow_the_formula_too() {
    let gpu = Gpu::new();
    let tinted = ResolvedLook {
        tint_rgb: [0.9, 0.3, 0.1],
        tint_alpha: 0.6,
        saturation: 1.4,
        ..NEUTRAL
    };
    let shapes = [
        // Partly outside the window, with square corners.
        ResolvedShape {
            center: [40.0, 40.0],
            half_size: [120.0, 90.0],
            corner_radius: 0.0,
            bevel_width: 1.0,
            ..PANE
        },
        // A bevel far wider than the pane.
        ResolvedShape {
            center: [150.0, 70.0],
            half_size: [60.0, 64.0],
            corner_radius: 60.0,
            bevel_width: 400.0,
            ..PANE
        },
    ];
    let mut cases = 0;
    for shape in shapes {
        for (look, grey) in [(tinted, Some(100)), (NEUTRAL, None), (tinted, None)] {
            for presence in [0.001, 0.73] {
                let scene = Scene {
                    look,
                    grey,
                    shape,
                    presence,
                    ..Scene::grey(0)
                };
                let base = gpu.water(scene, 0.0, 140.0, 0.0);
                for (caustics, scale, phase) in
                    [(0.001, 24.0, 6.2), (0.8, 37.5, 0.001), (1.0, 517.0, 2.7)]
                {
                    let got = gpu.water(scene, caustics, scale, phase);
                    assert_formula(&got, &base, scene, caustics, scale, phase);
                    cases += 1;
                }
            }
        }
    }
    assert_eq!(cases, 36);
}

#[test]
fn the_values_the_clock_hands_over_move_the_water() {
    let gpu = Gpu::new();
    let scene = Scene::grey(128);
    let base = gpu.water(scene, 0.0, 140.0, 0.0);
    // As given, and far out of range.
    for (caustics, caustic_scale_px) in [(0.6, 140.0), (9.0, 0.0), (1.0, f32::NAN)] {
        let effects = GlassEffects {
            caustics,
            caustic_scale_px,
            speed: 1.0,
            ..GlassEffects::default()
        };
        let mut clock = EffectClock::default();
        let mut last = base.clone();
        for _ in 0..3 {
            for _ in 0..8 {
                clock.step(effects, 0.1);
            }
            let values = clock.gpu(effects);
            gpu.pipeline
                .set_effects(&gpu.ctx.context, &values)
                .expect("set");
            let got = gpu.draw(scene);
            let [strength, scale, ..] = values.light;
            assert_formula(&got, &base, scene, strength, scale, values.film[3]);
            assert!(got != last, "{effects:?} stands still");
            last = got;
        }
    }
}

#[test]
fn the_rim_light_is_added_on_top_of_the_water() {
    let gpu = Gpu::new();
    let lit = Scene {
        look: ResolvedLook {
            rim_light: 1.0,
            light_weight: 1.0,
            ..NEUTRAL
        },
        ..Scene::grey(0)
    };
    for grey in [0, 128] {
        let plain = Scene::grey(grey);
        let lit = Scene {
            grey: Some(grey),
            ..lit
        };
        let alone = gpu.water(plain, 1.0, 140.0, 1.0);
        // Black takes the whole rim light without clipping it.
        let light = gpu.water(
            Scene {
                grey: Some(0),
                ..lit
            },
            0.0,
            140.0,
            1.0,
        );
        let both = gpu.water(lit, 1.0, 140.0, 1.0);
        for (x, y, i, _, _) in inside(SIZE, PANE) {
            for c in 0..3 {
                let want = alone[i + c].saturating_add(light[i + c]);
                assert!(
                    both[i + c].abs_diff(want) <= 1,
                    "grey {grey} channel {c} at ({x},{y}): got {} want {want}",
                    both[i + c]
                );
            }
        }
    }
}

/// `[qx, qy, phase, light]` as printed by `light` in the unit's sketch, in all four quadrants
/// and far from the origin.
const SKETCH: [[f32; 4]; 16] = [
    [-0.63671875, -0.38671875, 0.1875, 0.1507],
    [-0.75390625, 0.15625, 4.75, 0.3553],
    [0.54296875, -0.7421875, 4.125, 0.5708],
    [0.2734375, 0.484375, 5.375, 0.4844],
    [-0.96875, -1.71875, 3.9375, 0.2770],
    [-4.41796875, 4.7421875, 1.875, 0.4852],
    [4.859375, -5.94140625, 3.75, 0.1672],
    [4.9375, 4.90625, 2.375, 0.2528],
    [-9.35546875, -28.2109375, 4.25, 0.7107],
    [-20.7421875, 16.21875, 3.5, 0.2393],
    [17.5859375, -21.5390625, 3.8125, 0.2673],
    [8.265625, 23.3359375, 5.25, 0.2862],
    [-144.5859375, -117.3515625, 2.8125, 0.2045],
    [-20.73828125, 30.09375, 4.5, 0.4821],
    [149.859375, -96.1875, 0.25, 0.1737],
    [125.22265625, 103.23828125, 2.75, 0.5682],
];

#[test]
fn the_copy_of_the_formula_agrees_with_the_sketch() {
    for [qx, qy, phase, want] in SKETCH {
        let got = light([qx, qy], phase);
        assert!(
            (got - want).abs() <= 0.002,
            "({qx}, {qy}) phase {phase}: {got} want {want}"
        );
    }
}

/// A window far out in one corner of a huge pane: `sx` and `sy` say which.
fn far(size: u32, [sx, sy]: [f32; 2]) -> Scene {
    let half = size as f32 / 2.0;
    Scene {
        size,
        shape: ResolvedShape {
            center: [half - sx * 1400.0, half - sy * 700.0],
            half_size: [4000.0, 4000.0],
            ..PANE
        },
        ..Scene::grey(128)
    }
}

const QUADRANTS: [[f32; 2]; 4] = [[1.0, 1.0], [-1.0, 1.0], [1.0, -1.0], [-1.0, -1.0]];

#[test]
fn far_from_the_centre_the_formula_still_holds() {
    let gpu = Gpu::new();
    for quadrant in QUADRANTS {
        let scene = far(SIZE, quadrant);
        let base = gpu.water(scene, 0.0, 140.0, 0.0);
        for (scale, phase) in [(24.0, 0.4), (140.0, 2.2), (800.0, 6.1)] {
            let got = gpu.water(scene, 1.0, scale, phase);
            assert_formula(&got, &base, scene, 1.0, scale, phase);
        }
    }
}

#[test]
fn far_from_the_centre_the_net_stays_smooth_and_loops() {
    let gpu = Gpu::new();
    let last = f32::from_bits(TAU.to_bits() - 1);
    for quadrant in QUADRANTS {
        let scene = far(1024, quadrant);
        let side = scene.size as usize;
        for k in 0..8_u8 {
            let phase = TAU * f32::from(k) / 8.0;
            let got = gpu.water(scene, 0.6, 140.0, phase);
            let at = |x: usize, y: usize| got[(y * side + x) * 4];
            for (x, y) in (0..side - 1).flat_map(|y| (0..side - 1).map(move |x| (x, y))) {
                let v = at(x, y);
                let step = v.abs_diff(at(x + 1, y)).max(v.abs_diff(at(x, y + 1)));
                assert!(step <= 24, "{quadrant:?} {phase} at ({x},{y}): step {step}");
            }
            let change = mean(&got, scene) / 128.0 - 1.0;
            assert!(change.abs() <= 0.04, "{quadrant:?} {phase}: mean {change}");
        }
        let first = gpu.water(scene, 0.6, 140.0, 0.0);
        let end = gpu.water(scene, 0.6, 140.0, last);
        let worst = first.iter().zip(&end).map(|(a, b)| a.abs_diff(*b)).max();
        assert!(worst <= Some(1), "{quadrant:?}: {worst:?}");
    }
}
