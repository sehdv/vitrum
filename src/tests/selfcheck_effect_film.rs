//! The thin film of the glass shader, read back from the GPU and compared with a CPU copy of
//! the written formula.

use super::*;
use crate::d3d::D3dContext;
use crate::look::ResolvedLook;
use crate::types::TextureRegion;
use std::f32::consts::TAU;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE, D3D11_SUBRESOURCE_DATA,
    D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};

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
        let pixels: Vec<u8> = (0..SIZE * SIZE)
            .flat_map(|i| {
                let [b, g, r, _] = i.wrapping_mul(2_654_435_761).to_le_bytes();
                match scene.grey {
                    Some(v) => [v, v, v, 255],
                    None => [b ^ r, g, r, 255],
                }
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
        let centre = SIZE as f32 / 2.0;
        let mut lenses = [GpuLens::default(); MAX_LENSES];
        lenses[0] = GpuLens {
            rect: [centre, centre, 48.0, 32.0],
            params: [32.0, 1.0, 1.0, 0.0],
            tint: [0.0; 4],
        };
        let constants = GlassConstants::build(
            (SIZE, SIZE),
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

    /// `film` is `[strength, nm, variation, phase]`.
    fn film(&self, scene: Scene, film: [f32; 4]) -> Vec<u8> {
        let effects = GpuEffects {
            film,
            light: [0.0, 140.0, 0.0, 0.0],
        };
        self.pipeline
            .set_effects(&self.ctx.context, &effects)
            .expect("set");
        self.draw(scene)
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
fn inside(shape: ResolvedShape) -> impl Iterator<Item = (u32, u32, usize, [f32; 2], f32)> {
    (0..SIZE * SIZE).filter_map(move |i| {
        let (x, y) = (i % SIZE, i / SIZE);
        let (p, d) = pane(x, y, shape);
        let edge = (1.0 + d / shape.bevel_width.max(1.0)).clamp(0.0, 1.0);
        (d < -0.8).then_some((x, y, i as usize * 4, p, edge))
    })
}

fn wave(p: [f32; 2], phase: f32) -> f32 {
    [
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
        / 3.0
}

/// How far the film blends, and the colour `[b, g, r]` it blends towards.
fn film_at(film: [f32; 4], presence: f32, p: [f32; 2], edge: f32) -> (f32, [f32; 3]) {
    let [strength, nm, variation, phase] = film;
    let sin_t = 0.9 * edge / 1.33;
    let cos_t = (1.0 - sin_t * sin_t).sqrt();
    let d = nm * (1.0 + variation * wave(p, phase));
    let a = strength * presence * (0.18 + 0.62 * edge * edge);
    let colour =
        [465.0, 532.0, 630.0].map(|lambda| (TAU * 1.33 * d * cos_t / lambda).sin().powi(2));
    (0.75 * a, colour)
}

/// `got` is `base`, the same scene without film, moved as the formula says. Returns how many
/// pixels were compared.
fn assert_formula(got: &[u8], base: &[u8], film: [f32; 4], scene: Scene) -> usize {
    let Scene {
        shape, presence, ..
    } = scene;
    let mut compared = 0;
    for (x, y, i, p, edge) in inside(shape) {
        let (k, colour) = film_at(film, presence, p, edge);
        for (c, target) in colour.iter().enumerate() {
            let from = f32::from(base[i + c]);
            let want = from + (target * 255.0 - from) * k;
            assert!(
                (f32::from(got[i + c]) - want).abs() <= 1.5,
                "film {film:?} presence {presence} channel {c} at ({x},{y}): got {} want {want}",
                got[i + c]
            );
        }
        assert_eq!(got[i + 3], base[i + 3]);
        compared += 1;
    }
    compared
}

#[test]
fn no_film_or_no_presence_changes_no_bit() {
    let lit = ResolvedLook {
        frost: 0.5,
        tint_rgb: [0.2, 0.5, 0.9],
        tint_alpha: 0.3,
        refraction: 0.8,
        dispersion: 0.6,
        rim_light: 1.0,
        grain: 0.05,
        ..NEUTRAL
    };
    let busy = Scene {
        look: lit,
        shadow: 0.5,
        lens: true,
        grey: None,
        ..Scene::grey(0)
    };
    for scene in [Scene::grey(0), Scene::grey(255), busy] {
        let gpu = Gpu::new();
        let before = gpu.draw(scene);
        // The pipeline sanitizes nothing: only a strength above 0 may draw a film.
        for off in [
            [0.0, 420.0, 0.35, 0.0],
            [0.0, 900.0, 1.0, 2.0],
            [-0.0, 900.0, 1.0, 2.0],
            [-1.0, 900.0, 1.0, 2.0],
            [f32::NEG_INFINITY, 900.0, 1.0, 2.0],
            [f32::NAN, f32::NAN, f32::NAN, f32::NAN],
        ] {
            assert!(gpu.film(scene, off) == before, "{off:?}");
        }
        let gone = Scene {
            presence: 0.0,
            ..scene
        };
        let before = gpu.film(gone, [0.0, 420.0, 0.35, 0.0]);
        assert!(gpu.film(gone, [1.0, 900.0, 1.0, 2.0]) == before);
    }
}

#[test]
fn still_film_matches_the_formula_on_every_pixel() {
    let gpu = Gpu::new();
    for grey in [0, 128, 255] {
        let base = gpu.film(Scene::grey(grey), [0.0; 4]);
        for nm in [180.0, 420.0, 900.0] {
            for (strength, presence) in [(1.0, 1.0), (0.45, 1.0), (1.0, 0.5)] {
                let film = [strength, nm, 0.0, 0.0];
                let scene = Scene {
                    presence,
                    ..Scene::grey(grey)
                };
                let got = gpu.film(scene, film);
                assert_formula(&got, &base, film, scene);
                if (strength, presence) != (1.0, 1.0) || grey == 128 {
                    continue;
                }
                // The film shows on black and on white, as a colour and not a grey.
                let centre = ((SIZE / 2 * SIZE + SIZE / 2) * 4) as usize;
                let moved = [0, 1, 2].map(|c| got[centre + c].abs_diff(base[centre + c]));
                let (low, high) = (moved.iter().min(), moved.iter().max());
                assert!(high >= Some(&5), "grey {grey} {film:?} {moved:?}");
                assert!(high > low, "grey {grey} {film:?} {moved:?}");
            }
        }
    }
}

#[test]
fn moving_film_matches_the_waves_and_changes_with_the_phase() {
    let gpu = Gpu::new();
    let scene = Scene::grey(0);
    let base = gpu.film(scene, [0.0; 4]);
    for (nm, variation) in [(420.0, 0.35), (420.0, 1.0), (800.0, 1.0)] {
        let mut seen = vec![gpu.film(scene, [1.0, nm, 0.0, 0.0])];
        for phase in [0.0, 1.3, 4.0] {
            let film = [1.0, nm, variation, phase];
            let got = gpu.film(scene, film);
            assert_formula(&got, &base, film, scene);
            assert!(!seen.contains(&got), "{film:?} repeats a picture");
            seen.push(got);
        }
    }
}

#[test]
fn the_phase_loop_has_no_seam() {
    let gpu = Gpu::new();
    let last = f32::from_bits(TAU.to_bits() - 1);
    for nm in [80.0, 420.0, 1200.0] {
        for scene in [Scene::grey(0), Scene::grey(255)] {
            let first = gpu.film(scene, [1.0, nm, 1.0, 0.0]);
            let end = gpu.film(scene, [1.0, nm, 1.0, last]);
            let worst = first.iter().zip(&end).map(|(a, b)| a.abs_diff(*b)).max();
            assert!(worst <= Some(1), "nm {nm}: {worst:?}");
        }
    }
}

#[test]
fn the_film_lies_over_the_tint() {
    let gpu = Gpu::new();
    let scene = Scene {
        look: ResolvedLook {
            tint_rgb: [0.9, 0.3, 0.1],
            tint_alpha: 0.6,
            saturation: 1.4,
            ..NEUTRAL
        },
        ..Scene::grey(100)
    };
    let film = [1.0, 420.0, 0.0, 0.0];
    let base = gpu.film(scene, [0.0; 4]);
    assert_formula(&gpu.film(scene, film), &base, film, scene);
}

#[test]
fn the_rim_light_is_added_on_top_of_the_film() {
    let gpu = Gpu::new();
    let lit = Scene {
        look: ResolvedLook {
            rim_light: 1.0,
            light_weight: 1.0,
            ..NEUTRAL
        },
        ..Scene::grey(0)
    };
    for nm in [180.0, 420.0, 900.0] {
        let film = [1.0, nm, 0.0, 0.0];
        let alone = gpu.film(Scene::grey(0), film);
        let light = gpu.film(lit, [0.0; 4]);
        let both = gpu.film(lit, film);
        for (x, y, i, _, _) in inside(PANE) {
            for c in 0..3 {
                let want = alone[i + c].saturating_add(light[i + c]);
                assert!(
                    both[i + c].abs_diff(want) <= 1,
                    "nm {nm} channel {c} at ({x},{y}): got {} want {want}",
                    both[i + c]
                );
            }
        }
    }
}

#[test]
fn the_film_stays_under_lenses_and_inside_the_pane() {
    let gpu = Gpu::new();
    let scene = Scene {
        shadow: 0.7,
        lens: true,
        grey: None,
        ..Scene::grey(0)
    };
    let off = gpu.film(scene, [0.0; 4]);
    let on = gpu.film(scene, [1.0, 420.0, 0.35, 1.0]);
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
fn any_pane_follows_the_formula() {
    let gpu = Gpu::new();
    let pane = |center, half_size, corner_radius, squircle_power, bevel_width| ResolvedShape {
        center,
        half_size,
        corner_radius,
        squircle_power,
        bevel_width,
    };
    let shapes = [
        // Off centre and wider than tall, with squircle corners.
        pane([90.0, 150.0], [80.0, 50.0], 12.0, 4.5, 14.0),
        // A bevel far wider than the pane.
        pane([150.0, 70.0], [60.0, 64.0], 60.0, 2.0, 400.0),
        pane([128.0, 128.0], [100.0, 30.0], 30.0, 3.0, 0.0),
        // Partly outside the window, with square corners.
        pane([40.0, 40.0], [120.0, 90.0], 0.0, 2.0, 1.0),
    ];
    let films = [
        [1.0, 80.0, 1.0, 5.9],
        [0.8, 1200.0, 1.0, 2.2],
        [0.3, 640.0, 0.35, 0.001],
        [1.0, 420.0, 0.0, 3.1],
    ];
    let looks = [
        // (presence, surface pattern, backdrop)
        (1.0, [0.0; 4], 0),
        (0.25, [2.0, 24.0, 1.0, 0.7], 200),
    ];
    let mut cases = 0;
    for shape in shapes {
        for (presence, surface, grey) in looks {
            let scene = Scene {
                shape,
                surface,
                presence,
                ..Scene::grey(grey)
            };
            let base = gpu.film(scene, [0.0; 4]);
            for film in films {
                let got = gpu.film(scene, film);
                let compared = assert_formula(&got, &base, film, scene);
                assert!(compared > 4000, "{shape:?}: only {compared} pixels");
                cases += 1;
            }
        }
    }
    assert_eq!(cases, 32);
}
