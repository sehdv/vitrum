//! GPU readback checks: a faint lens shrinks only for a stronger one that is near it.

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

const W: u32 = 300;
const H: u32 = 200;
const RED: [f32; 4] = [1.0, 0.0, 0.0, 1.0];
const KS: [f32; 3] = [16.0, 32.0, 64.0];

fn flat() -> ResolvedLook {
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

fn rich() -> ResolvedLook {
    ResolvedLook {
        refraction: 1.0,
        dispersion: 1.0,
        rim_light: 1.0,
        ..LookParams::from_preset(GlassPreset::Frosted).resolve(0.5)
    }
}

fn lens(center: [f32; 2], half: [f32; 2], radius: f32, opacity: f32) -> GpuLens {
    GpuLens {
        rect: [center[0], center[1], half[0], half[1]],
        params: [radius, opacity, 1.0, 1.0],
        tint: RED,
    }
}

/// A 40 px lens.
fn at(x: f32, y: f32, opacity: f32) -> GpuLens {
    lens([x, y], [20.0, 20.0], 12.0, opacity)
}

/// The solid lens and a faint one beside it, `gap` px apart.
fn beside(gap: f32, opacity: f32) -> [GpuLens; 2] {
    [at(60.0, 100.0, 1.0), at(100.0 + gap, 100.0, opacity)]
}

#[derive(PartialEq)]
struct Image(Vec<u8>);

impl Image {
    fn rgba(&self, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * W + x) * 4) as usize;
        let p = &self.0[i..i + 4];
        [p[2], p[1], p[0], p[3]]
    }

    /// Red minus green, the measure of red lens glass over grey.
    fn red(&self, x: u32, y: u32) -> f32 {
        let [r, g, ..] = self.rgba(x, y);
        f32::from(r) - f32::from(g)
    }

    /// The largest channel difference and where it is, among the pixels `keep` takes.
    fn worst_in(&self, other: &Self, keep: impl Fn(u32, u32) -> bool) -> (u8, u32, u32) {
        pixels()
            .filter(|&(x, y)| keep(x, y))
            .map(|(x, y)| {
                let (a, b) = (self.rgba(x, y), other.rgba(x, y));
                let d = (0..4).map(|c| a[c].abs_diff(b[c])).max();
                (d.expect("channels"), x, y)
            })
            .max_by_key(|&(d, ..)| d)
            .expect("pixels")
    }

    fn worst(&self, other: &Self) -> (u8, u32, u32) {
        self.worst_in(other, |_, _| true)
    }
}

fn pixels() -> impl Iterator<Item = (u32, u32)> {
    (0..H).flat_map(|y| (0..W).map(move |x| (x, y)))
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

    /// A pane over nearly the whole window; every lens is in the group. A merge distance
    /// of 0 draws them unmerged, and `flat` looks get a grey backdrop.
    fn render(&self, look: ResolvedLook, list: &[GpuLens], k: f32) -> Image {
        self.render_as(look, list, k, u32::from(u16::MAX), 2.0)
    }

    /// `render` with a chosen group and lens corner power.
    fn render_as(
        &self,
        look: ResolvedLook,
        list: &[GpuLens],
        k: f32,
        mask: u32,
        power: f32,
    ) -> Image {
        let mut data = Vec::new();
        for y in 0..H {
            for x in 0..W {
                let n = (x / 3 * 37 + y / 5 * 91 + (x / 7) * (y / 2) * 13) % 251;
                data.extend_from_slice(&if look.refraction == 0.0 {
                    [128, 128, 128, 255]
                } else {
                    [(x ^ y) as u8, (n * 3 % 251) as u8, n as u8, 255]
                });
            }
        }
        let desc = D3D11_TEXTURE2D_DESC {
            Width: W,
            Height: H,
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
            SysMemPitch: W * 4,
            SysMemSlicePitch: 0,
        };
        let out_desc = D3D11_TEXTURE2D_DESC {
            BindFlags: D3D11_BIND_RENDER_TARGET.0 as u32,
            ..desc
        };
        let device = &self.ctx.device;
        let (mut src, mut srv, mut dst, mut rtv) = (None, None, None, None);
        // SAFETY: `data` holds W x H BGRA texels as described, and each view matches the
        // bind flag of its texture.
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
            (W, H),
            [0.0, 0.0, 1.0, 1.0],
            ResolvedShape {
                center: [150.0, 100.0],
                half_size: [148.0, 98.0],
                corner_radius: 8.0,
                squircle_power: 2.0,
                bevel_width: 6.0,
            },
            DropShadow {
                opacity: 0.0,
                blur_px: 12.0,
                offset_y_px: 0.0,
            },
            look,
            lenses,
            list.len() as u32,
            None,
            0.0,
            0.0,
        )
        .with_liquid(
            LiquidParams {
                merge_px: k,
                lens_corner_power: power,
                ..LiquidParams::default()
            }
            .to_gpu(mask),
        );
        self.pipeline
            .draw(
                &self.ctx.context,
                &rtv.expect("target view"),
                &srv,
                &srv,
                (W, H),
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
                        width: W,
                        height: H,
                    },
                )
                .expect("readback"),
        )
    }
}

fn coverage(d: f32) -> f32 {
    let t = ((d - 0.75) / -1.5).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The circular rounded box of the shader.
fn sdf(p: [f32; 2], lens: GpuLens) -> f32 {
    let radius = lens.params[0];
    let q = [0, 1].map(|i| (p[i] - lens.rect[i]).abs() - (lens.rect[i + 2] - radius));
    q[0].max(0.0).hypot(q[1].max(0.0)) + q[0].max(q[1]).min(0.0) - radius
}

/// The opacity a member grows towards: its own, up to that of a stronger one near it.
fn near_top(own: GpuLens, k: f32, list: &[GpuLens]) -> f32 {
    let radius = |l: GpuLens| l.params[0].min(l.rect[2].min(l.rect[3]));
    list.iter().fold(own.params[1], |top, &other| {
        let core = [0, 1].map(|i| {
            let apart = (own.rect[i] - other.rect[i]).abs();
            let own_core = own.rect[i + 2] - radius(own);
            (apart - own_core - (other.rect[i + 2] - radius(other))).max(0.0)
        });
        let gap = core[0].hypot(core[1]) - radius(own) - radius(other);
        let t = ((gap - k) / (-0.5 * k)).clamp(0.0, 1.0);
        let near = t * t * (3.0 - 2.0 * t);
        top.max(own.params[1] + (other.params[1] - own.params[1]) * near)
    })
}

/// The group's alpha at `p`.
fn group_alpha(p: [f32; 2], k: f32, list: &[GpuLens]) -> f32 {
    let (mut d, mut op, mut own) = (0.0, 0.0, 0.0f32);
    for (i, &b) in list.iter().enumerate() {
        let ob = b.params[1];
        let top = near_top(b, k, list);
        let db = sdf(p, b) + (top - ob) / top * (b.rect[2].min(b.rect[3]) + k + 2.0);
        own = own.max(coverage(db) * ob);
        let h = if i == 0 {
            1.0
        } else {
            (0.5 + 0.5 * (d - db) / k).clamp(0.0, 1.0)
        };
        d = if i == 0 {
            db
        } else {
            d + (db - d) * h - k * h * (1.0 - h)
        };
        op += (ob - op) * h;
    }
    (coverage(d) * op).max(own)
}

/// Beyond this gap two lenses share no pixel, not even of a shadow.
fn out_of_reach(k: f32) -> f32 {
    (k + 12.0).max(k / 2.0 + 28.0) + 2.0
}

#[test]
fn a_faint_member_far_away_looks_as_unmerged() {
    // The 40 px lenses at (4, 60) and (134, 60), then other places, sizes and corners.
    let pairs = [
        [at(24.0, 80.0, 1.0), at(154.0, 80.0, 0.5)],
        [at(154.0, 80.0, 0.5), at(24.0, 80.0, 1.0)],
        [at(40.0, 30.0, 1.0), at(40.0, 170.0, 0.5)],
        [at(40.0, 40.0, 0.7), at(220.0, 150.0, 0.05)],
        [
            lens([50.0, 100.0], [40.0, 12.0], 0.0, 1.0),
            lens([230.0, 100.0], [6.0, 60.0], 6.0, 0.3),
        ],
        // Corners as round as the lens allows.
        [
            lens([40.0, 60.0], [12.0, 12.0], 12.0, 1.0),
            lens([240.0, 140.0], [20.0, 20.0], 20.0, 0.5),
        ],
    ];
    for rig in [Rig::new(), Rig::warp()] {
        for look in [flat(), rich()] {
            for list in pairs {
                let plain = rig.render(look, &list, 0.0);
                for k in KS {
                    let worst = rig.render(look, &list, k).worst(&plain);
                    assert!(worst.0 <= 1, "k {k} {:?}: {worst:?}", list.map(|l| l.rect));
                }
            }
        }
    }
}

#[test]
fn sixteen_mixed_members_far_apart_look_as_unmerged() {
    let list: [GpuLens; MAX_LENSES] = std::array::from_fn(|i| {
        let center = [30.0 + 56.0 * (i % 5) as f32, 24.0 + 48.0 * (i / 5) as f32];
        lens(center, [3.0, 3.0], 3.0, 1.0 - (i * 7 % 16) as f32 / 17.0)
    });
    let rig = Rig::new();
    for look in [flat(), rich()] {
        let plain = rig.render(look, &list, 0.0);
        for k in [8.0, 16.0] {
            let worst = rig.render(look, &list, k).worst(&plain);
            assert!(worst.0 <= 1, "k {k}: {worst:?}");
        }
    }
}

#[test]
fn from_the_merge_distance_on_a_faint_member_has_its_full_size() {
    let rig = Rig::new();
    for look in [flat(), rich()] {
        for k in KS {
            for opacity in [0.9, 0.5, 0.05] {
                for gap in [k, k + 1.0, k + 4.0, out_of_reach(k)] {
                    let list = beside(gap, opacity);
                    let plain = rig.render(look, &list, 0.0);
                    let inside = |x: u32, y: u32| {
                        let p = [x as f32 + 0.5, y as f32 + 0.5];
                        gap >= out_of_reach(k) || list.iter().any(|&l| sdf(p, l) < -0.75)
                    };
                    let worst = rig.render(look, &list, k).worst_in(&plain, inside);
                    assert!(worst.0 <= 1, "k {k} gap {gap} {opacity}: {worst:?}");
                }
            }
        }
    }
}

#[test]
fn the_image_follows_the_rule_from_overlap_to_far() {
    let rig = Rig::new();
    let full = rig
        .render(flat(), &[at(150.0, 100.0, 1.0)], 0.0)
        .red(150, 100);
    for k in [8.0, 16.0, 32.0, 64.0] {
        let mut lists: Vec<Vec<GpuLens>> = Vec::new();
        for opacity in [0.02, 0.5, 0.9, 1.0] {
            for gap in [-30.0, 0.0, k / 4.0, k / 2.0, 0.65 * k, 0.8 * k, k, 2.0 * k] {
                lists.push(beside(gap, opacity).to_vec());
            }
        }
        // A chain: the third lens is near the middle one and far from the first.
        let chain = vec![
            at(50.0, 100.0, 0.3),
            at(94.0, 100.0, 0.6),
            at(138.0, 100.0, 1.0),
        ];
        if k <= 32.0 {
            assert_eq!(near_top(chain[0], k, &chain), 0.6);
        }
        lists.push(chain);
        for list in &lists {
            let image = rig.render(flat(), list, k);
            for (x, y) in pixels() {
                // The pane's own anti-aliased edge is not the group's.
                if !(12..288).contains(&x) || !(12..188).contains(&y) {
                    continue;
                }
                let p = [x as f32 + 0.5, y as f32 + 0.5];
                let want = group_alpha(p, k, list) * full;
                assert!(
                    (image.red(x, y) - want).abs() <= 3.0,
                    "k {k} {:?} at ({x},{y}): {} want {want}",
                    list.iter().map(|l| (l.rect, l.params)).collect::<Vec<_>>(),
                    image.red(x, y)
                );
            }
        }
    }
}

/// The largest channel difference, without its place: quick over thousands of images.
fn largest(a: &Image, b: &Image) -> u8 {
    a.0.iter()
        .zip(&b.0)
        .fold(0, |most, (a, b)| most.max(a.abs_diff(*b)))
}

/// Goes from `from` to `to` in `steps`. A large change is no jump if it takes several parts
/// of the step, so that none of the eight holds most of it.
fn assert_no_jump(
    rig: &Rig,
    k: f32,
    from: f32,
    to: f32,
    steps: u32,
    list: impl Fn(f32) -> [GpuLens; 2],
) {
    let draw = |i: u32| {
        let v = from + (to - from) * i as f32 / (8 * steps) as f32;
        rig.render(flat(), &list(v), k)
    };
    let mut before = draw(0);
    for step in 1..=steps {
        let now = draw(8 * step);
        let whole = largest(&now, &before);
        if whole > 24 {
            let mut last = before;
            for part in 1..=8 {
                let next = draw(8 * (step - 1) + part);
                let got = largest(&next, &last);
                assert!(
                    got <= whole / 2 + 4,
                    "k {k} from {from} to {to} step {step} part {part}: {got} of {whole}"
                );
                last = next;
            }
        }
        before = now;
    }
}

#[test]
fn moving_together_and_fading_never_jump() {
    let rig = Rig::new();
    for k in KS {
        for opacity in [0.05, 0.5] {
            assert_no_jump(&rig, k, 90.0, -20.0, 110, |gap| beside(gap, opacity));
        }
        for gap in [-20.0, 4.0, 0.75 * k, k, 90.0] {
            assert_no_jump(&rig, k, 0.0, 1.0, 50, |opacity| beside(gap, opacity));
        }
    }
}

// Attack.

fn roll(seed: &mut u64, n: u64) -> u64 {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 7;
    *seed ^= *seed << 17;
    *seed % n
}

fn pick(seed: &mut u64, from: &[f32]) -> f32 {
    from[roll(seed, from.len() as u64) as usize]
}

#[test]
fn attack_a_stronger_lens_outside_the_group_shrinks_nothing() {
    let rig = Rig::new();
    let faint = at(60.0, 100.0, 0.5);
    let far = at(250.0, 100.0, 1.0);
    let mut cases = 0;
    for x in [60.0, 80.0, 100.0, 108.0] {
        let outsider = at(x, 100.0, 1.0);
        for (list, mask) in [
            ([faint, outsider, far], 0b101),
            ([outsider, faint, far], 0b110),
        ] {
            for look in [flat(), rich()] {
                let plain = rig.render(look, &list, 0.0);
                for k in KS {
                    let worst = rig.render_as(look, &list, k, mask, 2.0).worst(&plain);
                    assert!(worst.0 <= 1, "k {k} x {x} mask {mask}: {worst:?}");
                    cases += 1;
                }
            }
        }
    }
    assert_eq!(cases, 48);
}

/// Random lenses in six places so far apart that no two share a pixel.
/// At a merge distance of 64 the fold adds up several far members; see design.md, 4.
#[test]
fn attack_random_members_out_of_reach_look_as_unmerged() {
    let mut seed = 0x51F0_A3C7_u64;
    let mut cases = 0;
    for rig in [Rig::new(), Rig::warp()] {
        for k in [0.0005, 0.5, 2.0, 16.0, 32.0] {
            for case in 0..12 {
                let mut list: Vec<GpuLens> = (0..6u8)
                    .map(|i| {
                        let center = [
                            50.0 + 100.0 * f32::from(i % 3),
                            50.0 + 100.0 * f32::from(i / 3),
                        ];
                        let half = [0, 1].map(|_| pick(&mut seed, &[0.5, 1.0, 4.0, 10.0]));
                        let radius = pick(&mut seed, &[0.0, 0.5, 1.0]) * half[0].min(half[1]);
                        let opacity =
                            pick(&mut seed, &[0.0, 0.002, 0.0021, 0.02, 0.3, 0.7, 0.999, 1.0]);
                        lens(center, half, radius, opacity)
                    })
                    .collect();
                // One more, opaque and as far away as numbers go.
                let away = pick(&mut seed, &[1e4, 1e8, 1e20, 1e37, -1e37]);
                list.push(at(away, 100.0, 1.0));
                list.swap(6, case % 7);
                let power = pick(&mut seed, &[2.0, 5.0, 8.0]);
                let look = if case % 2 == 0 { flat() } else { rich() };
                let plain = rig.render_as(look, &list, 0.0, 0, power);
                let merged = rig.render_as(look, &list, k, u32::from(u16::MAX), power);
                let worst = merged.worst(&plain);
                assert!(
                    worst.0 <= 1,
                    "k {k} case {case} power {power}: {worst:?} {:?}",
                    list.iter().map(|l| (l.rect, l.params)).collect::<Vec<_>>()
                );
                cases += 1;
            }
        }
    }
    assert_eq!(cases, 120);
}

/// Corners facing each other, where the boxes are nearer than the lenses.
#[test]
fn attack_diagonal_neighbours_at_the_merge_distance() {
    let rig = Rig::new();
    let mut cases = 0;
    // From 16 px on, neither lens stands in the shadow of the other.
    for k in [16.0f32, 32.0, 64.0] {
        for radius in [0.0, 8.0, 20.0] {
            for turn in [[1.0, 1.0], [-1.0, 1.0], [-1.0, -1.0], [1.0, -1.0]] {
                // Core corners `k + 2 radius` apart on the diagonal.
                let step =
                    40.0 - 2.0 * radius + (k + 2.0 * radius) * std::f32::consts::FRAC_1_SQRT_2;
                let (x, y) = (150.0 - turn[0] * step / 2.0, 100.0 - turn[1] * step / 2.0);
                let list = [
                    lens([x, y], [20.0, 20.0], radius, 1.0),
                    lens(
                        [x + turn[0] * step, y + turn[1] * step],
                        [20.0, 20.0],
                        radius,
                        0.4,
                    ),
                ];
                let plain = rig.render(flat(), &list, 0.0);
                let inside = |x: u32, y: u32| {
                    let p = [x as f32 + 0.5, y as f32 + 0.5];
                    list.iter().any(|&l| sdf(p, l) < -0.75)
                };
                let worst = rig.render(flat(), &list, k).worst_in(&plain, inside);
                assert!(worst.0 <= 1, "k {k} radius {radius} {turn:?}: {worst:?}");
                cases += 1;
            }
        }
    }
    assert_eq!(cases, 36);
}

/// Lenses crowded on one spot follow the strongest of all, as before.
#[test]
fn attack_crowded_members_still_follow_the_strongest() {
    let rig = Rig::new();
    let full = rig
        .render(flat(), &[at(150.0, 100.0, 1.0)], 0.0)
        .red(150, 100);
    let mut seed = 0xC0FFEE_u64;
    let mut cases = 0;
    for _ in 0..40 {
        let k = pick(&mut seed, &[0.5, 2.0, 8.0, 32.0, 64.0]);
        let list: Vec<GpuLens> = (0..2 + roll(&mut seed, 15))
            .map(|_| {
                let center = [147 + roll(&mut seed, 7), 97 + roll(&mut seed, 7)].map(|v| v as f32);
                let half = [0, 1].map(|_| pick(&mut seed, &[12.0, 20.0, 45.0]));
                let opacity = pick(&mut seed, &[0.0021, 0.02, 0.3, 0.7, 1.0]);
                lens(center, half, 12.0, opacity)
            })
            .collect();
        let top = list.iter().map(|l| l.params[1]).fold(0.0, f32::max);
        let image = rig.render(flat(), &list, k);
        for (x, y) in pixels() {
            if !(12..288).contains(&x) || !(12..188).contains(&y) {
                continue;
            }
            let p = [x as f32 + 0.5, y as f32 + 0.5];
            let (mut d, mut op, mut own) = (0.0, 0.0, 0.0f32);
            for (i, &b) in list.iter().enumerate() {
                let ob = b.params[1];
                let db = sdf(p, b) + (top - ob) / top * (b.rect[2].min(b.rect[3]) + k + 2.0);
                own = own.max(coverage(db) * ob);
                let h = if i == 0 {
                    1.0
                } else {
                    (0.5 + 0.5 * (d - db) / k).clamp(0.0, 1.0)
                };
                d = if i == 0 {
                    db
                } else {
                    d + (db - d) * h - k * h * (1.0 - h)
                };
                op += (ob - op) * h;
            }
            let want = (coverage(d) * op).max(own) * full;
            assert!(
                (image.red(x, y) - want).abs() <= 3.0,
                "k {k} at ({x},{y}): {} want {want}",
                image.red(x, y)
            );
        }
        cases += 1;
    }
    assert_eq!(cases, 40);
}

/// Halves a large step again and again, following the half that changes more. A smooth
/// change soon shrinks with the step, a jump keeps its size.
fn assert_continuous(
    rig: &Rig,
    what: &str,
    k: f32,
    values: &[f32],
    list: &dyn Fn(f32) -> Vec<GpuLens>,
) {
    let draw = |v: f32| rig.render(flat(), &list(v), k);
    assert!(values.len() > 1);
    let mut before = draw(values[0]);
    for pair in values.windows(2) {
        let now = draw(pair[1]);
        let whole = largest(&now, &before);
        if whole > 24 {
            let (mut low, mut high) = (pair[0], pair[1]);
            let (mut a, mut b) = (before, draw(pair[1]));
            let mut halvings = 0;
            while largest(&a, &b) > whole / 2 + 4 {
                assert!(
                    halvings < 12,
                    "{what}, k {k}: a jump of {} at {low}",
                    largest(&a, &b)
                );
                let middle = (low + high) / 2.0;
                let image = draw(middle);
                if largest(&a, &image) > largest(&image, &b) {
                    (high, b) = (middle, image);
                } else {
                    (low, a) = (middle, image);
                }
                halvings += 1;
            }
        }
        before = now;
    }
}

#[test]
fn attack_no_jump_at_small_distances_diagonals_and_chains() {
    let rig = Rig::new();
    let gaps: Vec<f32> = (0..=50).map(|i| 40.0 - i as f32).collect();
    let opacities: Vec<f32> = (0..=40).map(|i| i as f32 / 40.0).collect();
    for k in [0.5, 2.0, 8.0, 64.0] {
        assert_continuous(&rig, "diagonal", k, &gaps, &|gap| {
            vec![
                lens([80.0, 60.0], [30.0, 10.0], 0.0, 1.0),
                lens([116.0 + gap, 76.0 + gap], [6.0, 6.0], 6.0, 0.1),
            ]
        });
        // The middle lens comes from above and links the faint one to the solid one.
        assert_continuous(&rig, "chain", k, &gaps, &|gap| {
            vec![
                at(60.0, 120.0, 0.2),
                at(104.0, 120.0 - 40.0 - gap, 0.5),
                at(148.0, 120.0, 1.0),
            ]
        });
        // The strong lens fades in beside two faint ones.
        assert_continuous(&rig, "fade", k, &opacities, &|opacity| {
            vec![
                at(60.0, 100.0, 0.2),
                at(101.0, 100.0, opacity),
                at(148.0, 100.0, 0.6),
            ]
        });
    }
}
