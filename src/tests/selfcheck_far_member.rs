//! GPU readback checks for a merged group with a member parked far outside the window.

use super::*;
use crate::d3d::D3dContext;
use crate::liquid::LiquidParams;
use crate::look::{GlassPreset, LookParams};
use crate::types::TextureRegion;
use windows::Win32::Foundation::HMODULE;
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_WARP, D3D_FEATURE_LEVEL_11_0};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE, D3D11_CREATE_DEVICE_BGRA_SUPPORT,
    D3D11_SDK_VERSION, D3D11_SUBRESOURCE_DATA, D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT,
    D3D11CreateDevice,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};

const SIZE: u32 = 256;
const HALF: [f32; 2] = [30.0, 26.0];

fn rich() -> ResolvedLook {
    ResolvedLook {
        refraction: 1.0,
        dispersion: 1.0,
        rim_light: 1.0,
        ..LookParams::from_preset(GlassPreset::Frosted).resolve(0.5)
    }
}

fn lens(center: [f32; 2], half: [f32; 2], opacity: f32, tint: [f32; 4]) -> GpuLens {
    GpuLens {
        rect: [center[0], center[1], half[0], half[1]],
        params: [20.0, opacity, 1.0, 1.0],
        tint,
    }
}

#[derive(Clone, Copy)]
struct Liquid {
    k: f32,
    power: f32,
}

#[derive(PartialEq)]
struct Image(Vec<u8>);

impl Image {
    fn rgba(&self, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * SIZE + x) * 4) as usize;
        let p = &self.0[i..i + 4];
        [p[2], p[1], p[0], p[3]]
    }

    /// The largest channel difference and where it is.
    fn worst(&self, other: &Self) -> (u8, u32, u32) {
        let (i, d) = self
            .0
            .iter()
            .zip(&other.0)
            .map(|(a, b)| a.abs_diff(*b))
            .enumerate()
            .max_by_key(|&(_, d)| d)
            .expect("pixels");
        let at = i as u32 / 4;
        (d, at % SIZE, at / SIZE)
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

    /// The software rasteriser beside the default adapter.
    fn warp() -> Self {
        let (mut device, mut context) = (None, None);
        // SAFETY: the out-pointers are valid local slots.
        unsafe {
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_WARP,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                Some(&[D3D_FEATURE_LEVEL_11_0]),
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )
            .expect("WARP device");
        }
        let ctx = D3dContext {
            device: device.expect("device"),
            context: context.expect("context"),
            ..D3dContext::new().expect("D3D11 device")
        };
        let pipeline = GlassPipeline::new(&ctx.device).expect("pipeline");
        Self { ctx, pipeline }
    }

    /// A pane over nearly the whole window and a busy backdrop; every lens is in the group.
    fn render(&self, list: &[GpuLens], liquid: Liquid) -> Image {
        let mut data = Vec::new();
        for y in 0..SIZE {
            for x in 0..SIZE {
                let n = (x / 3 * 37 + y / 5 * 91 + (x / 7) * (y / 2) * 13) % 251;
                data.extend_from_slice(&[(x ^ y) as u8, (n * 3 % 251) as u8, n as u8, 255]);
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
        lenses[..list.len()].copy_from_slice(list);
        let constants = GlassConstants::build(
            (SIZE, SIZE),
            [0.0, 0.0, 1.0, 1.0],
            ResolvedShape {
                center: [128.0, 128.0],
                half_size: [126.0, 126.0],
                corner_radius: 8.0,
                squircle_power: 2.0,
                bevel_width: 6.0,
            },
            DropShadow {
                opacity: 0.0,
                blur_px: 12.0,
                offset_y_px: 0.0,
            },
            rich(),
            lenses,
            list.len() as u32,
            None,
            0.0,
            0.0,
        )
        .with_liquid(
            LiquidParams {
                merge_px: liquid.k,
                lens_corner_power: liquid.power,
                ..LiquidParams::default()
            }
            .to_gpu(u32::from(u16::MAX)),
        );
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

const TINTS: [[f32; 4]; 3] = [
    [1.0, 0.0, 0.0, 0.8],
    [0.0, 0.2, 1.0, 0.5],
    [0.0, 1.0, 0.0, 0.0],
];
const FAR: [f32; 8] = [1e3, 3e4, 1e5, 1e6, 1e8, 1e12, 1e20, 1e37];
const POWERS: [f32; 3] = [2.0, 5.0, 8.0];

/// One lens, a joined pair, and the fifteen that leave one slot free.
fn groups() -> [Vec<GpuLens>; 3] {
    let at = |x: f32, y: f32, i: usize| lens([x, y], HALF, 1.0, TINTS[i % 3]);
    let fifteen = (0..15)
        .map(|i| {
            let (col, row) = ((i % 4) as f32, (i / 4) as f32);
            lens(
                [38.0 + col * 60.0, 38.0 + row * 60.0],
                [24.0, 22.0],
                1.0 - (i % 3) as f32 * 0.2,
                TINTS[i % 3],
            )
        })
        .collect();
    [
        vec![at(100.0, 110.0, 0)],
        vec![at(90.0, 128.0, 0), at(162.0, 128.0, 1)],
        fifteen,
    ]
}

fn parked(distance: f32) -> [[f32; 2]; 4] {
    [
        [distance, 100.0],
        [-distance, 100.0],
        [100.0, -distance],
        [-distance, distance],
    ]
}

fn far_lens(center: [f32; 2]) -> GpuLens {
    lens(center, HALF, 1.0, [0.1, 0.9, 0.1, 0.8])
}

/// Draws every slot, direction and distance and lists what differs from `near` alone.
fn check(rig: &Rig, near: &[GpuLens], k: f32, power: f32, distances: &[f32]) {
    let liquid = Liquid { k, power };
    let alone = rig.render(near, liquid);
    let bare = rig.render(&[], liquid);
    // There is something to lose.
    for l in near {
        let (x, y) = (l.rect[0] as u32, l.rect[1] as u32);
        assert_ne!(alone.rgba(x, y), bare.rgba(x, y), "lens at {x},{y}");
    }
    let mut slots = vec![0, near.len() / 2, near.len()];
    slots.dedup();
    let mut wrong = Vec::new();
    for &distance in distances {
        for center in parked(distance) {
            for &slot in &slots {
                let mut list = near.to_vec();
                list.insert(slot, far_lens(center));
                let worst = rig.render(&list, liquid).worst(&alone);
                if worst.0 > 1 {
                    wrong.push(format!("{center:?} slot {slot}: {worst:?}"));
                }
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "{} members, k {k}, power {power}: {wrong:#?}",
        near.len()
    );
}

#[test]
fn a_far_member_leaves_the_group_alone() {
    for rig in [Rig::new(), Rig::warp()] {
        for near in groups() {
            for power in POWERS {
                check(&rig, &near, 32.0, power, &FAR);
            }
        }
    }
}

#[test]
fn a_far_member_leaves_a_hard_or_wide_merge_alone() {
    let rig = Rig::new();
    for near in groups() {
        for power in POWERS {
            // Below 0.001 the shader takes the nearer member without blending.
            check(&rig, &near, 0.0005, power, &FAR);
            // A merge distance of 10 000 px: only what lies well beyond it is far.
            check(&rig, &near, 1e4, power, &FAR[2..]);
        }
    }
}

#[test]
fn several_far_members_change_nothing() {
    for rig in [Rig::new(), Rig::warp()] {
        for power in POWERS {
            let liquid = Liquid { k: 32.0, power };
            let near = &groups()[1];
            let alone = rig.render(near, liquid);
            let bare = rig.render(&[], liquid);
            for distance in FAR {
                let [right, left, up, corner] = parked(distance).map(far_lens);
                for pair in [[right, right], [right, left], [corner, up]] {
                    let first = [pair[0], pair[1], near[0], near[1]];
                    let between = [pair[0], near[0], pair[1], near[1]];
                    for list in [first, between] {
                        let worst = rig.render(&list, liquid).worst(&alone);
                        assert!(worst.0 <= 1, "{power} {distance}: {worst:?}");
                    }
                    // A group that is all far draws the bare pane.
                    let worst = rig.render(&pair, liquid).worst(&bare);
                    assert!(worst.0 <= 1, "{power} {distance} all far: {worst:?}");
                }
            }
        }
    }
}

/// The largest difference that the far members make to the near ones, on one rig.
fn disturbance(rig: &Rig, near: &[GpuLens], list: &[GpuLens], liquid: Liquid) -> (u8, u32, u32) {
    rig.render(list, liquid).worst(&rig.render(near, liquid))
}

#[test]
fn attack_every_distance_direction_and_shape() {
    // Quarter decades from 1e3 px to the largest number there is.
    let distances: Vec<f32> = (12..=154)
        .map(|i| 10f64.powf(f64::from(i) / 4.0).min(f64::from(f32::MAX)) as f32)
        .collect();
    // Half size, corner radius and opacity of the far member. None is stronger than the
    // near ones, and one at 0.002 or less is not drawn at all.
    let shapes = [
        ([30.0, 26.0], 20.0, 1.0),
        ([1.0, 1.0], 0.0, 0.5),
        ([400.0, 3.0], 3.0, 0.003),
        ([3.0, 400.0], 0.0, 0.002),
        ([0.0, 0.0], 0.0, 1.0),
    ];
    let directions: [[f32; 2]; 8] = [
        [1.0, 0.0],
        [1.0, 1.0],
        [0.0, 1.0],
        [-1.0, 1.0],
        [-1.0, 0.0],
        [-1.0, -1.0],
        [0.0, -1.0],
        [1.0, -1.0],
    ];
    let near = &groups()[1];
    let (mut cases, mut wrong) = (0, Vec::new());
    for rig in [Rig::new(), Rig::warp()] {
        for power in POWERS {
            let liquid = Liquid { k: 32.0, power };
            let alone = rig.render(near, liquid);
            for (i, &distance) in distances.iter().enumerate() {
                // Every direction and shape meets every distance over the three powers.
                for turn in 0..3 {
                    let n = i + turn * 5 + power as usize;
                    let direction = directions[n % 8];
                    let (half, radius, opacity) = shapes[(n / 3) % 5];
                    let center = direction.map(|d| d * distance + 100.0);
                    let mut far = lens(center, half, opacity, [0.1, 0.9, 0.1, 0.8]);
                    far.params[0] = radius;
                    let mut list = near.clone();
                    list.insert(turn, far);
                    let worst = rig.render(&list, liquid).worst(&alone);
                    cases += 1;
                    if worst.0 > 1 {
                        wrong.push(format!(
                            "power {power} at {center:?} half {half:?} opacity {opacity} \
                             slot {turn}: {worst:?}"
                        ));
                    }
                }
            }
        }
    }
    assert_eq!(cases, 2 * 3 * 143 * 3);
    assert!(wrong.is_empty(), "{} of {cases}: {wrong:#?}", wrong.len());
}

fn roll(seed: &mut u64, n: u64) -> usize {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 7;
    *seed ^= *seed << 17;
    (*seed % n) as usize
}

#[test]
fn attack_near_and_far_members_mixed_at_random() {
    let mut seed = 0x9E37_79B9_u64;
    let (mut cases, mut wrong) = (0, Vec::new());
    for rig in [Rig::new(), Rig::warp()] {
        for _ in 0..250 {
            let count = 2 + roll(&mut seed, 15);
            let near_count = 1 + roll(&mut seed, count as u64 - 1);
            let near: Vec<_> = (0..near_count)
                .map(|_| {
                    let center = [0, 1].map(|_| 20.0 + roll(&mut seed, 216) as f32);
                    let half = [0, 1].map(|_| 6.0 + roll(&mut seed, 30) as f32);
                    let opacity = [1.0, 0.7, 0.3][roll(&mut seed, 3)];
                    lens(center, half, opacity, TINTS[roll(&mut seed, 3)])
                })
                .collect();
            let top = near.iter().fold(0.0f32, |top, l| top.max(l.params[1]));
            let mut list = near.clone();
            for _ in near_count..count {
                // Several may share one spot, where their distances tie.
                let distance = [1e3, 7e4, 3e7, 2e19, 1e37][roll(&mut seed, 5)];
                let center = parked(distance)[roll(&mut seed, 4)];
                let opacity = top * [1.0, 0.5][roll(&mut seed, 2)];
                let far = lens(center, HALF, opacity, TINTS[roll(&mut seed, 3)]);
                list.insert(roll(&mut seed, list.len() as u64 + 1), far);
            }
            let liquid = Liquid {
                k: [0.0005, 4.0, 32.0, 64.0][roll(&mut seed, 4)],
                power: POWERS[roll(&mut seed, 3)],
            };
            let worst = disturbance(&rig, &near, &list, liquid);
            cases += 1;
            if worst.0 > 1 {
                wrong.push(format!(
                    "case {cases}: {near_count} of {count}, k {}, power {}: {worst:?}",
                    liquid.k, liquid.power
                ));
            }
        }
    }
    assert_eq!(cases, 500);
    assert!(wrong.is_empty(), "{} of {cases}: {wrong:#?}", wrong.len());
}

#[test]
fn near_members_still_blend() {
    // 12 px apart, with the middle of the gap at (126, 128).
    let pair = &groups()[1];
    for rig in [Rig::new(), Rig::warp()] {
        for power in POWERS {
            let middle = |list: &[GpuLens], k: f32| {
                let image = rig.render(list, Liquid { k, power });
                image.rgba(126, 128)
            };
            let bare = middle(&[], 32.0);
            // Without a blend the gap holds only the lenses' shadows.
            let apart = middle(pair, 0.0005);
            let bridged = middle(pair, 32.0);
            assert_ne!(bridged, bare, "{power}: a bridge");
            assert_ne!(bridged, apart, "{power}: a bridge");
            // Both lenses give the bridge its colour, in either order.
            for side in 0..2 {
                let mut other = pair.clone();
                other[side].tint = [1.0, 1.0, 0.0, 1.0];
                assert_ne!(middle(&other, 32.0), bridged, "{power}: lens {side}");
            }
        }
    }
}
