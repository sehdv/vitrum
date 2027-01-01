//! The moving grain of the glass shader, read back from the GPU. Frame 0 is compared with the
//! same shader without the frame number, the later frames with a CPU copy of the hash.

use super::*;
use crate::d3d::D3dContext;
use crate::effects::{EffectClock, GlassEffects};
use crate::look::ResolvedLook;
use crate::types::TextureRegion;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE, D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};

const SIZE: u32 = 256;
const GRAIN: f32 = 0.2;
const FRAMES: u32 = 64;
/// The square of pixels, well inside the pane, that the drift test compares.
const CROP: std::ops::Range<i32> = 96..160;

/// The line of the shader that picks the noise, and the one it replaced.
const NOISE: &str = "float n = effect_light.z > 0.5 ? relief_hash(px + float2(0.0, 4099.0 * effect_light.z)).x : ign(px);";
const STILL: &str = "float n = ign(px);";

#[derive(Clone, Copy)]
struct Scene {
    /// One grey everywhere, or noise.
    grey: Option<u8>,
    grain: f32,
    presence: f32,
    lens: bool,
    shadow: f32,
    size: [u32; 2],
}

const GREY: Scene = Scene {
    grey: Some(128),
    grain: GRAIN,
    presence: 1.0,
    lens: false,
    shadow: 0.0,
    size: [SIZE, SIZE],
};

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

    /// The pipeline with the grain as it was before the frame number.
    fn still() -> Self {
        assert_eq!(VITRUM_GLASS_PS_HLSL.matches(NOISE).count(), 1, "noise line");
        let mut gpu = Self::new();
        let source = VITRUM_GLASS_PS_HLSL.replace(NOISE, STILL);
        gpu.pipeline.ps =
            create_pixel_shader(&gpu.ctx.device, &source, "ps_glass").expect("still shader");
        gpu
    }

    /// Draws `scene` at grain `frame`, with film and water light at `effects`; BGRA.
    fn draw(&self, scene: Scene, frame: u32, effects: f32) -> Vec<u8> {
        let values = GpuEffects {
            film: [effects, 420.0, 0.35, 1.0],
            light: [effects, 140.0, frame as f32, 0.0],
        };
        self.pipeline
            .set_effects(&self.ctx.context, &values)
            .expect("set");
        let [w, h] = scene.size;
        let centre = [w as f32 / 2.0, h as f32 / 2.0];
        let pixels: Vec<u8> = (0..w * h)
            .flat_map(|i| {
                let [b, g, r, _] = i.wrapping_mul(2_654_435_761).to_le_bytes();
                match scene.grey {
                    Some(v) => [v, v, v, 255],
                    None => [b ^ r, g, r, 255],
                }
            })
            .collect();
        let desc = D3D11_TEXTURE2D_DESC {
            Width: w,
            Height: h,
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
            SysMemPitch: w * 4,
            SysMemSlicePitch: 0,
        };
        let (mut src, mut srv, mut dst, mut rtv) = (None, None, None, None);
        let device = &self.ctx.device;
        // SAFETY: `pixels` holds w * h BGRA texels and each view matches the bind flag.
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
        lenses[0] = GpuLens {
            rect: [centre[0], centre[1], 48.0, 32.0],
            params: [32.0, 1.0, 1.0, 0.0],
            tint: [0.0; 4],
        };
        let look = ResolvedLook {
            frost: 0.0,
            tint_rgb: [0.0; 3],
            tint_alpha: 0.0,
            refraction: 0.0,
            dispersion: 0.0,
            saturation: 1.0,
            rim_light: 0.0,
            grain: scene.grain,
            light_weight: 0.0,
            blur_passes: 0,
            blur_offset: 0.5,
        };
        let constants = GlassConstants::build(
            (w, h),
            [0.0, 0.0, 1.0, 1.0],
            ResolvedShape {
                center: centre,
                half_size: centre.map(|c| c - 16.0),
                corner_radius: 40.0,
                squircle_power: 2.0,
                bevel_width: 32.0,
            },
            DropShadow {
                opacity: scene.shadow,
                blur_px: 12.0,
                offset_y_px: 4.0,
            },
            look,
            lenses,
            u32::from(scene.lens),
            None,
            0.0,
            0.0,
        )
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
                (w, h),
                &constants,
            )
            .expect("draw");
        self.ctx
            .readback_region_bgra(
                &dst.expect("target"),
                TextureRegion {
                    x: 0,
                    y: 0,
                    width: w,
                    height: h,
                },
            )
            .expect("readback")
    }
}

/// The blue channel at `[x, y]`.
fn at(picture: &[u8], x: i32, y: i32) -> f64 {
    f64::from(picture[(y as usize * SIZE as usize + x as usize) * 4])
}

/// `ign` of the shader at the centre of pixel `[x, y]`.
fn ign(x: i32, y: i32) -> f32 {
    let dot = (x as f32 + 0.5) * 0.067_110_56 + (y as f32 + 0.5) * 0.005_837_15;
    (52.982_918 * dot.fract()).fract()
}

/// The first value of `relief_hash`.
fn hash(x: i32, y: i32) -> f32 {
    let mut v = (x as u32).wrapping_mul(73_856_093) ^ (y as u32).wrapping_mul(19_349_663);
    v = v.wrapping_add(11);
    v = (v ^ (v >> 16)).wrapping_mul(2_654_435_769);
    v = (v ^ (v >> 13)).wrapping_mul(1_540_483_477);
    ((v ^ (v >> 16)) >> 8) as f32 / 16_777_216.0
}

#[test]
fn frame_zero_is_the_picture_without_the_frame_number() {
    let (gpu, still) = (Gpu::new(), Gpu::still());
    let noise = Scene { grey: None, ..GREY };
    let scenes = [
        GREY,
        noise,
        Scene {
            lens: true,
            ..noise
        },
        Scene {
            presence: 0.5,
            shadow: 0.4,
            ..noise
        },
        Scene {
            grain: 0.0,
            ..noise
        },
    ];
    for (n, scene) in scenes.into_iter().enumerate() {
        for effects in [0.0, 0.6] {
            let want = still.draw(scene, 0, effects);
            assert!(gpu.draw(scene, 0, effects) == want, "scene {n} {effects}");
        }
    }
}

#[test]
fn each_frame_has_its_own_grain_of_the_written_formula() {
    let gpu = Gpu::new();
    for frame in [0, 1, 2, 31, 63] {
        let got = gpu.draw(GREY, frame, 0.0);
        let mut off = 0_u32;
        for y in 40..216 {
            for x in 40..216 {
                let n = if frame == 0 {
                    ign(x, y)
                } else {
                    hash(x, y + 4099 * frame as i32)
                };
                let want = 128.0 + 255.0 * GRAIN * (n - 0.5);
                off += u32::from((at(&got, x, y) - f64::from(want)).abs() > 1.0);
            }
        }
        // `ign` wraps within a rounding step on a few pixels.
        assert!(off < 31, "frame {frame}: {off} pixels off");
    }
}

/// Mean and standard deviation of the pane well inside its edge.
fn mean_and_spread(picture: &[u8]) -> (f64, f64) {
    let values: Vec<f64> = (40..216)
        .flat_map(|y| (40..216).map(move |x| (x, y)))
        .map(|(x, y)| at(picture, x, y))
        .collect();
    let mean = values.iter().sum::<f64>() / values.len() as f64;
    let square = values.iter().map(|v| (v - mean).powi(2)).sum::<f64>();
    (mean, (square / values.len() as f64).sqrt())
}

/// The crop shifted by `[dx, dy]`, with mean 0 and length 1.
fn unit_crop(picture: &[u8], dx: i32, dy: i32) -> Vec<f64> {
    let mut values: Vec<f64> = CROP
        .flat_map(|y| CROP.map(move |x| (x, y)))
        .map(|(x, y)| at(picture, x + dx, y + dy))
        .collect();
    let mean = values.iter().sum::<f64>() / values.len() as f64;
    values.iter_mut().for_each(|v| *v -= mean);
    let length = values.iter().map(|v| v * v).sum::<f64>().sqrt();
    values.iter_mut().for_each(|v| *v /= length);
    values
}

#[test]
fn frames_keep_mean_and_spread_and_never_drift() {
    let gpu = Gpu::new();
    let frames: Vec<Vec<u8>> = (0..FRAMES).map(|f| gpu.draw(GREY, f, 0.0)).collect();
    let (mean, spread) = mean_and_spread(&frames[0]);
    for (n, picture) in frames.iter().enumerate() {
        let (m, s) = mean_and_spread(picture);
        assert!((m - mean).abs() < 0.5, "frame {n}: mean {m} for {mean}");
        assert!(
            (s / spread - 1.0).abs() < 0.05,
            "frame {n}: spread {s} for {spread}"
        );
        assert!(!frames[..n].contains(picture), "frame {n} repeats");

        let next = (n + 1) % frames.len();
        let here = unit_crop(picture, 0, 0);
        for dy in -8..=8 {
            for dx in -8..=8 {
                let there = unit_crop(&frames[next], dx, dy);
                let same: f64 = here.iter().zip(&there).map(|(a, b)| a * b).sum();
                assert!(
                    same.abs() < 0.15,
                    "frames {n}, {next} at {dx}, {dy}: {same}"
                );
            }
        }
    }
}

#[test]
fn the_frame_number_changes_only_grain_inside_the_pane() {
    let gpu = Gpu::new();
    let plain = Scene {
        grey: None,
        grain: 0.0,
        lens: true,
        shadow: 0.4,
        ..GREY
    };
    for effects in [0.0, 0.6] {
        let want = gpu.draw(plain, 0, effects);
        for frame in [1, 63] {
            assert!(
                gpu.draw(plain, frame, effects) == want,
                "grain 0, frame {frame}"
            );
        }
    }
    let grainy = Scene {
        grain: GRAIN,
        ..plain
    };
    let (first, later) = (gpu.draw(grainy, 0, 0.6), gpu.draw(grainy, 5, 0.6));
    assert!(first != later);
    // Outside the pane's box lies only the shadow.
    for i in 0..(SIZE * SIZE) as usize {
        let (x, y) = (i % SIZE as usize, i / SIZE as usize);
        if !(15..241).contains(&x) || !(15..241).contains(&y) {
            assert_eq!(first[i * 4..i * 4 + 4], later[i * 4..i * 4 + 4], "{x}, {y}");
        }
    }
}

#[test]
fn frame_zero_stays_the_same_for_every_look() {
    let (gpu, still) = (Gpu::new(), Gpu::still());
    let mut cases = 0;
    for grain in [0.0, 0.001, 0.0011, 0.01, 0.03, 0.25] {
        for grey in [Some(0), Some(1), Some(128), Some(254), Some(255), None] {
            for presence in [0.01, 0.5, 1.0] {
                for (lens, size) in [(false, [SIZE, SIZE]), (true, [255, 131])] {
                    let scene = Scene {
                        grey,
                        grain,
                        presence,
                        lens,
                        shadow: 0.4,
                        size,
                    };
                    let want = still.draw(scene, 0, 0.0);
                    assert!(
                        gpu.draw(scene, 0, 0.0) == want,
                        "grain {grain}, grey {grey:?}, presence {presence}, {size:?}"
                    );
                    cases += 1;
                }
            }
        }
    }
    assert_eq!(cases, 216);
}

#[test]
fn every_grain_strength_keeps_mean_and_spread_over_all_frames() {
    let gpu = Gpu::new();
    for grain in [0.01, 0.03, 0.25] {
        let scene = Scene { grain, ..GREY };
        let first = gpu.draw(scene, 0, 0.0);
        let (mean, spread) = mean_and_spread(&first);
        assert!(spread > 0.0);
        for frame in 1..FRAMES {
            let (m, s) = mean_and_spread(&gpu.draw(scene, frame, 0.0));
            assert!((m - mean).abs() < 0.5, "{grain}, {frame}: {m} for {mean}");
            assert!(
                (s / spread - 1.0).abs() < 0.05,
                "{grain}, {frame}: {s} for {spread}"
            );
        }
    }
}

/// The far rows and columns of an 8K screen, where the hash takes its largest positions.
#[test]
fn the_grain_holds_at_the_far_edge_of_an_8k_screen() {
    let (gpu, still) = (Gpu::new(), Gpu::still());
    for size in [[7680, 128], [128, 4320]] {
        let scene = Scene { size, ..GREY };
        assert!(
            gpu.draw(scene, 0, 0.0) == still.draw(scene, 0, 0.0),
            "{size:?}"
        );
        for frame in [1, 62, 63] {
            let got = gpu.draw(scene, frame, 0.0);
            let [w, h] = size.map(|v| v as i32);
            let (mut checked, mut off) = (0, 0);
            for y in h - 80..h - 48 {
                for x in w - 80..w - 48 {
                    let n = hash(x, y + 4099 * frame as i32);
                    let want = f64::from(128.0 + 255.0 * GRAIN * (n - 0.5));
                    let value = f64::from(got[(y * w + x) as usize * 4]);
                    off += i32::from((value - want).abs() > 1.0);
                    checked += 1;
                }
            }
            assert_eq!(checked, 32 * 32, "{size:?}");
            assert_eq!(off, 0, "{size:?}, frame {frame}");
        }
    }
}

/// The frames a window really shows, at the usual tick and after long stalls that skip some.
#[test]
fn the_clock_never_shows_a_shifted_copy_of_the_picture_before() {
    let gpu = Gpu::new();
    for dt in [1.0 / 12.0, 0.25] {
        let mut clock = EffectClock::default();
        let mut shown = Vec::new();
        for _ in 0..70 {
            assert!(clock.step(GlassEffects::FILM_GRAIN, dt));
            shown.push(clock.gpu(GlassEffects::FILM_GRAIN).light[2] as u32);
        }
        // Every hashed pair is alike to the test above; these take the start and the wrap.
        for pair in shown.windows(2).filter(|p| p[0] < 4 || p[1] < p[0]) {
            let (before, after) = (gpu.draw(GREY, pair[0], 0.0), gpu.draw(GREY, pair[1], 0.0));
            // Three corners of the pane; the drift test above takes its middle.
            for [ox, oy] in [[-56, -56], [56, -56], [56, 56]] {
                let here = unit_crop(&before, ox, oy);
                for dy in -8..=8 {
                    for dx in -8..=8 {
                        let there = unit_crop(&after, ox + dx, oy + dy);
                        let same: f64 = here.iter().zip(&there).map(|(a, b)| a * b).sum();
                        assert!(same.abs() < 0.15, "{pair:?} at {dx}, {dy}: {same}");
                    }
                }
            }
        }
    }
}
