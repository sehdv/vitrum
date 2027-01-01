//! GPU readback checks for lens merging.

use super::*;
use crate::d3d::D3dContext;
use crate::liquid::LiquidParams;
use crate::look::{GlassPreset, LookParams};
use crate::types::TextureRegion;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE, D3D11_SUBRESOURCE_DATA,
    D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};

const SIZE: u32 = 256;
const RED: [f32; 4] = [1.0, 0.0, 0.0, 1.0];
const HALF: [f32; 2] = [30.0, 26.0];

/// No tint, highlights or bending on a grey backdrop: red minus green is the lens opacity.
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

fn lens(center: [f32; 2], half: [f32; 2], opacity: f32, tint: [f32; 4]) -> GpuLens {
    GpuLens {
        rect: [center[0], center[1], half[0], half[1]],
        params: [20.0, opacity, 1.0, 1.0],
        tint,
    }
}

/// A red lens of the common size.
fn red(x: f32, y: f32, opacity: f32) -> GpuLens {
    lens([x, y], HALF, opacity, RED)
}

#[derive(Clone, Copy)]
struct Liquid {
    k: f32,
    mask: u32,
    power: f32,
}

fn merged(k: f32, mask: u32) -> Liquid {
    Liquid {
        k,
        mask,
        power: 2.0,
    }
}

const OFF: Liquid = Liquid {
    k: 0.0,
    mask: 0,
    power: 2.0,
};

#[derive(PartialEq)]
struct Image(Vec<u8>);

impl Image {
    fn rgba(&self, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * SIZE + x) * 4) as usize;
        let p = &self.0[i..i + 4];
        [p[2], p[1], p[0], p[3]]
    }

    /// Red minus green, the measure of red lens glass over grey.
    fn red(&self, x: u32, y: u32) -> f32 {
        let [r, g, ..] = self.rgba(x, y);
        f32::from(r) - f32::from(g)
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

    /// A pane over nearly the whole window; `flat` looks get grey, others a busy backdrop.
    fn render(&self, look: ResolvedLook, list: &[GpuLens], liquid: Liquid) -> Image {
        let mut data = Vec::new();
        for y in 0..SIZE {
            for x in 0..SIZE {
                let n = (x / 3 * 37 + y / 5 * 91 + (x / 7) * (y / 2) * 13) % 251;
                data.extend_from_slice(&if look.refraction == 0.0 {
                    [128, 128, 128, 255]
                } else {
                    [(x ^ y) as u8, (n * 3 % 251) as u8, n as u8, 255]
                });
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
            look,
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
            .to_gpu(liquid.mask),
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

fn pixels() -> impl Iterator<Item = (u32, u32)> {
    (0..SIZE).flat_map(|y| (0..SIZE).map(move |x| (x, y)))
}

/// Overlapping and separate lenses, with mixed tints, boosts and opacities.
fn layouts() -> [Vec<GpuLens>; 3] {
    let blue = [0.2, 0.4, 0.9, 0.6];
    let mut boosted = lens([150.0, 130.0], [40.0, 30.0], 0.7, blue);
    boosted.params = [30.0, 0.7, 0.6, 1.8];
    [
        vec![red(110.0, 120.0, 1.0), boosted, red(128.0, 150.0, 0.4)],
        vec![red(50.0, 60.0, 1.0), red(200.0, 190.0, 0.8)],
        (0..MAX_LENSES)
            .map(|i| {
                let at = [48.0 + 52.0 * (i % 4) as f32, 48.0 + 52.0 * (i / 4) as f32];
                let tint = if i % 2 == 0 { RED } else { blue };
                lens(at, [24.0, 22.0], 1.0 - 0.05 * i as f32, tint)
            })
            .collect(),
    ]
}

#[test]
fn without_a_group_nothing_changes() {
    let rig = Rig::new();
    for list in layouts() {
        for look in [rich(), flat()] {
            let plain = rig.render(look, &list, OFF);
            for liquid in [
                merged(0.0, 0xFFFF),
                merged(-4.0, 0xFFFF),
                merged(f32::NAN, 0xFFFF),
                merged(32.0, 0),
                merged(32.0, !((1u32 << list.len()) - 1)),
            ] {
                assert!(rig.render(look, &list, liquid) == plain);
            }
        }
    }
}

#[test]
fn one_member_is_exact() {
    let rig = Rig::new();
    for list in layouts() {
        for power in [2.0, 4.5] {
            let plain = rig.render(rich(), &list, Liquid { power, ..OFF });
            for member in 0..list.len() {
                for k in [0.3, 32.0, 64.0] {
                    let liquid = Liquid {
                        power,
                        ..merged(k, 1 << member)
                    };
                    let image = rig.render(rich(), &list, liquid);
                    assert!(
                        image == plain,
                        "member {member} k {k} power {power}: {:?}",
                        image.worst(&plain)
                    );
                }
            }
        }
    }
}

#[test]
fn members_far_apart_look_as_unmerged() {
    let rig = Rig::new();
    for k in [0.3f32, 4.0, 8.0, 16.0, 32.0, 64.0] {
        let gap = (k + 12.0).max(k / 2.0 + 28.0) + 2.0;
        // Centre distances: straight edges face each other, or the two corner circles do.
        let diagonal = (gap + 40.0) / std::f32::consts::SQRT_2;
        for offset in [
            [2.0 * HALF[0] + gap, 0.0],
            [0.0, 2.0 * HALF[1] + gap],
            [20.0 + diagonal, 12.0 + diagonal],
        ] {
            // Unequal members are smaller still, so only equal ones bound the reach.
            for opacity in [[1.0, 1.0], [0.3, 0.3], [0.05, 0.05]] {
                let a = [64.0, 64.0];
                let list = [
                    red(a[0], a[1], opacity[0]),
                    lens(
                        [a[0] + offset[0], a[1] + offset[1]],
                        HALF,
                        opacity[1],
                        [0.2, 0.4, 0.9, 0.6],
                    ),
                ];
                let plain = rig.render(rich(), &list, OFF);
                let worst = rig.render(rich(), &list, merged(k, 3)).worst(&plain);
                assert!(worst.0 <= 1, "k {k} {offset:?} {opacity:?}: {worst:?}");
            }
        }
    }
}

#[test]
fn close_lenses_are_bridged() {
    let rig = Rig::new();
    for power in [2.0, 4.0, 8.0] {
        for half in [HALF, [12.0, 40.0], [44.0, 14.0]] {
            for vertical in [false, true] {
                let mut b = [128.0, 128.0];
                let mut a = b;
                let i = usize::from(vertical);
                a[i] -= half[i] + 4.0;
                b[i] += half[i] + 4.0;
                for opacity in [1.0, 0.6] {
                    let list = [lens(a, half, opacity, RED), lens(b, half, opacity, RED)];
                    let off = Liquid { power, ..OFF };
                    let on = Liquid {
                        power,
                        ..merged(32.0, 3)
                    };
                    let full = rig.render(flat(), &list, off).red(a[0] as u32, a[1] as u32);
                    assert!(full > 40.0 * opacity, "tint does not show: {full}");
                    assert_eq!(rig.render(flat(), &list, off).red(128, 128), 0.0);
                    let got = rig.render(flat(), &list, on).red(128, 128);
                    assert!(
                        (got - full).abs() <= 1.0,
                        "{half:?} {power} {vertical} {opacity}: {got} of {full}"
                    );
                }
            }
        }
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
        let f = k.max(2.0);
        let t = ((gap - f) / (-0.5 * f)).clamp(0.0, 1.0);
        let near = t * t * (3.0 - 2.0 * t);
        top.max(own.params[1] + (other.params[1] - own.params[1]) * near)
    })
}

/// The group's alpha at `p`, folded as the design says.
fn group_alpha(p: [f32; 2], k: f32, list: &[GpuLens]) -> f32 {
    let (mut d, mut op, mut own) = (f32::MAX, 0.0, 0.0f32);
    for (i, &b) in list.iter().enumerate() {
        let ob = b.params[1];
        let top = near_top(b, k, list);
        let db = sdf(p, b) + (top - ob) / top * (b.rect[2].min(b.rect[3]) + k + 2.0);
        own = own.max(coverage(db) * ob);
        let h = if i == 0 {
            1.0
        } else if k < 0.001 {
            f32::from(u8::from(db < d))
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

#[test]
fn the_shape_and_opacity_follow_the_fold() {
    let rig = Rig::new();
    let full = rig
        .render(flat(), &[red(128.0, 128.0, 1.0)], OFF)
        .red(128, 128);
    for k in [8.0, 32.0, 64.0] {
        for opacity in [
            [1.0, 1.0, 1.0],
            [0.6, 0.6, 0.6],
            [1.0, 0.3, 0.7],
            [0.5, 0.8, 0.2],
            [0.02, 1.0, 0.02],
        ] {
            for centers in [
                [[80.0, 100.0], [146.0, 104.0], [118.0, 156.0]],
                [[100.0, 120.0], [130.0, 130.0], [200.0, 180.0]],
            ] {
                let list: [GpuLens; 3] =
                    std::array::from_fn(|i| red(centers[i][0], centers[i][1], opacity[i]));
                for count in [2, 3] {
                    let list = &list[..count];
                    let image = rig.render(flat(), list, merged(k, 0xFFFF));
                    for (x, y) in pixels() {
                        let p = [x as f32 + 0.5, y as f32 + 0.5];
                        let want = group_alpha(p, k, list) * full;
                        // The pane's own anti-aliased edge is not the group's.
                        if (12..244).contains(&x) && (12..244).contains(&y) {
                            assert!(
                                (image.red(x, y) - want).abs() <= 3.0,
                                "k {k} {opacity:?} {centers:?} {count} at ({x},{y}): {} want {want}",
                                image.red(x, y)
                            );
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn values_blend_halfway_between_equal_lenses() {
    let rig = Rig::new();
    let green = [0.0, 1.0, 0.0, 1.0];
    let list = [
        lens([94.0, 128.0], HALF, 1.0, RED),
        lens([162.0, 128.0], HALF, 1.0, green),
    ];
    let image = rig.render(flat(), &list, merged(32.0, 3));
    let [r, g, b, _] = image.rgba(128, 128);
    let [left, right] = [94, 162].map(|x| image.rgba(x, 128));
    for (got, i) in [(r, 0), (g, 1), (b, 2)] {
        let want = (f32::from(left[i]) + f32::from(right[i])) / 2.0;
        // The pixel centre is half a pixel past the middle.
        assert!(
            (f32::from(got) - want).abs() <= 6.0,
            "channel {i}: {got} want {want}"
        );
    }
}

/// A solid lens and one fading in over it, at a few overlaps and sizes.
const FADES: [([f32; 2], [f32; 2]); 5] = [
    ([140.0, 128.0], HALF),
    ([158.0, 140.0], HALF),
    ([180.0, 128.0], HALF),
    ([120.0, 128.0], [14.0, 14.0]),
    ([128.0, 128.0], [50.0, 16.0]),
];

#[test]
fn a_fading_member_never_thins_the_solid_lens() {
    let rig = Rig::new();
    let solid = red(110.0, 128.0, 1.0);
    let without = rig.render(flat(), &[solid], OFF);
    for k in [0.3, 8.0, 32.0, 64.0] {
        for (center, half) in FADES {
            for step in 0..=50 {
                let list = [solid, lens(center, half, step as f32 / 50.0, RED)];
                for list in [list, [list[1], list[0]]] {
                    let image = rig.render(flat(), &list, merged(k, 3));
                    for (x, y) in pixels() {
                        let p = [x as f32 + 0.5, y as f32 + 0.5];
                        if sdf(p, solid) < 0.75 {
                            assert!(
                                image.red(x, y) >= without.red(x, y) - 1.0,
                                "k {k} {center:?} step {step} at ({x},{y}): {} under {}",
                                image.red(x, y),
                                without.red(x, y)
                            );
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn a_barely_visible_member_hardly_shows() {
    let rig = Rig::new();
    let solid = red(110.0, 128.0, 1.0);
    let without = rig.render(rich(), &[solid], OFF);
    let mut bad = Vec::new();
    for k in [0.0005, 0.3, 8.0, 32.0, 64.0] {
        for (center, half) in FADES {
            let list = [solid, lens(center, half, 0.02, RED)];
            for list in [list, [list[1], list[0]]] {
                let worst = rig.render(rich(), &list, merged(k, 3)).worst(&without);
                if worst.0 > 8 {
                    bad.push((k, center, half, worst));
                }
            }
        }
    }
    assert!(bad.is_empty(), "k, centre, half, (change, x, y): {bad:?}");
}

/// Members centred on or in the solid lens; a separate droplet may close a neck faster.
#[test]
fn the_outline_grows_gradually() {
    let rig = Rig::new();
    let solid = red(110.0, 128.0, 1.0);
    let full = rig.render(flat(), &[solid], OFF).red(110, 128);
    let near = |set: &[bool], x: u32, y: u32| {
        (-2i32..=2)
            .flat_map(|dy| (-2i32..=2).map(move |dx| (dx, dy)))
            .filter(|(dx, dy)| dx * dx + dy * dy <= 6)
            .any(|(dx, dy)| {
                let (x, y) = (x.wrapping_add_signed(dx), y.wrapping_add_signed(dy));
                x < SIZE && y < SIZE && set[(y * SIZE + x) as usize]
            })
    };
    for (center, half) in [FADES[0], FADES[3], FADES[4]] {
        let mut before: Vec<bool> = Vec::new();
        for step in 0..=50 {
            let opacity = step as f32 / 50.0;
            let list = [solid, lens(center, half, opacity, RED)];
            let image = rig.render(flat(), &list, merged(64.0, 3));
            // Half of the fainter opacity: what the group covers, however faint it is there.
            let least = if step == 0 { 0.5 } else { opacity * 0.5 } * full;
            let now: Vec<bool> = pixels().map(|(x, y)| image.red(x, y) >= least).collect();
            if step > 0 {
                for (x, y) in pixels() {
                    let i = (y * SIZE + x) as usize;
                    assert!(
                        now[i] == before[i] || near(if now[i] { &before } else { &now }, x, y),
                        "{center:?} {half:?} step {step}: outline jumps at ({x},{y})"
                    );
                }
            }
            before = now;
        }
    }
}

#[test]
fn a_lens_outside_the_group_keeps_its_place() {
    let rig = Rig::new();
    let a = red(90.0, 128.0, 1.0);
    let b = red(166.0, 128.0, 1.0);
    let out = lens([160.0, 130.0], [20.0, 40.0], 1.0, [0.0, 1.0, 0.0, 1.0]);
    let group = merged(32.0, 0b011);
    let above = rig.render(rich(), &[a, b, out], group);
    assert!(rig.render(rich(), &[a, out, b], merged(32.0, 0b101)) == above);
    let below = rig.render(rich(), &[out, a, b], merged(32.0, 0b110));
    assert!(below != above);
    // On top the outsider hides the group; below, the solid group hides it.
    let alone = rig.render(rich(), &[out], OFF);
    let bare = rig.render(rich(), &[a, b], group);
    let at = (160, 128);
    assert_eq!(above.rgba(at.0, at.1), alone.rgba(at.0, at.1));
    assert_eq!(below.rgba(at.0, at.1), bare.rgba(at.0, at.1));
}

#[test]
fn members_at_the_threshold_neither_join_nor_anchor() {
    let rig = Rig::new();
    let a = red(90.0, 128.0, 1.0);
    let b = red(156.0, 128.0, 0.6);
    let out = lens([120.0, 130.0], [20.0, 40.0], 1.0, [0.0, 1.0, 0.0, 1.0]);
    let want = rig.render(rich(), &[out, a, b], merged(32.0, 0b110));
    for opacity in [0.0, 0.002, -1.0] {
        let ghost = red(120.0, 100.0, opacity);
        let got = rig.render(rich(), &[ghost, out, a, b], merged(32.0, 0b1101));
        assert!(got == want, "opacity {opacity}: {:?}", got.worst(&want));
    }
}

#[test]
fn swapping_members_keeps_the_image() {
    let rig = Rig::new();
    let mut a = red(100.0, 120.0, 1.0);
    let mut b = lens([150.0, 140.0], [40.0, 20.0], 1.0, [0.2, 0.4, 0.9, 0.6]);
    b.params = [6.0, 1.0, 0.5, 1.7];
    let far = red(210.0, 40.0, 0.9);
    for k in [8.0, 32.0, 64.0] {
        for opacity in [[1.0, 1.0], [1.0, 0.3], [0.05, 0.8]] {
            (a.params[1], b.params[1]) = (opacity[0], opacity[1]);
            let one = rig.render(rich(), &[a, b], merged(k, 3));
            let two = rig.render(rich(), &[b, a], merged(k, 3));
            let worst = one.worst(&two);
            assert!(worst.0 <= 1, "k {k} {opacity:?}: {worst:?}");
        }
    }
    let one = rig.render(rich(), &[a, b, far], merged(16.0, 7));
    let two = rig.render(rich(), &[far, b, a], merged(16.0, 7));
    assert!(one.worst(&two).0 <= 1, "{:?}", one.worst(&two));
}

#[test]
fn sixteen_members_stay_opaque_and_lit() {
    let rig = Rig::new();
    for k in [0.3, 32.0, 64.0] {
        for spread in [0.0, 6.0, 30.0, 52.0] {
            for power in [2.0, 8.0] {
                let list: [GpuLens; MAX_LENSES] = std::array::from_fn(|i| {
                    let at = [
                        48.0 + spread * (i % 4) as f32,
                        48.0 + spread * (i / 4) as f32,
                    ];
                    red(at[0], at[1], if i % 3 == 0 { 0.01 } else { 1.0 })
                });
                let liquid = Liquid {
                    power,
                    ..merged(k, 0xFFFF)
                };
                let image = rig.render(flat(), &list, liquid);
                for (x, y) in pixels() {
                    if (12..244).contains(&x) && (12..244).contains(&y) {
                        let [r, g, b, alpha] = image.rgba(x, y);
                        assert!(
                            alpha == 255 && r.min(g).min(b) > 20,
                            "k {k} {spread} at ({x},{y}): {r} {g} {b} {alpha}"
                        );
                    }
                }
                for l in list.iter().filter(|l| l.params[1] == 1.0) {
                    let at = image.red(l.rect[0] as u32, l.rect[1] as u32);
                    assert!(at > 40.0, "k {k} {spread}: {at} at {:?}", l.rect);
                }
            }
        }
    }
}

/// Repeatable numbers in `0..n`.
fn roll(seed: &mut u64, n: u64) -> u64 {
    *seed = seed
        .wrapping_mul(6_364_136_223_846_793_005)
        .wrapping_add(1_442_695_040_888_963_407);
    (*seed >> 33) % n
}

fn pick(seed: &mut u64, from: &[f32]) -> f32 {
    from[roll(seed, from.len() as u64) as usize]
}

fn random_lens(seed: &mut u64) -> GpuLens {
    let at = [40 + roll(seed, 177), 40 + roll(seed, 177)].map(|v| v as f32);
    let half = [0, 1].map(|_| pick(seed, &[1.0, 6.0, 18.0, 30.0, 47.5, 140.0]));
    let opacity = pick(seed, &[0.0, 0.002, 0.0021, 0.01, 0.3, 0.999, 1.0, 1.0]);
    let mut l = lens(at, half, opacity, RED);
    l.params[0] = pick(seed, &[0.0, 1.0, 0.5, 2.0]).min(half[0].min(half[1]));
    l
}

#[test]
fn random_groups_never_thin_a_member_or_break() {
    let rig = Rig::new();
    let mut seed = 7;
    let mut cases = 0;
    for _ in 0..60 {
        let count = 2 + roll(&mut seed, 15) as usize;
        let list: Vec<GpuLens> = (0..count).map(|_| random_lens(&mut seed)).collect();
        let k = pick(&mut seed, &[0.001, 0.3, 0.49, 1.0, 8.0, 32.0, 64.0]);
        let power = pick(&mut seed, &[2.0, 5.0, 8.0]);
        let on = Liquid {
            power,
            ..merged(k, 0xFFFF)
        };
        let image = rig.render(flat(), &list, on);
        let exact = merged(k, (1 << count) - 1);
        assert!(rig.render(flat(), &list, Liquid { power, ..exact }) == image);
        // Fainter members are smaller in the group by design.
        let top = list.iter().map(|l| l.params[1]).fold(0.0, f32::max);
        let alone: Vec<Image> = list
            .iter()
            .filter(|l| l.params[1] == top)
            .map(|&l| rig.render(flat(), &[l], Liquid { power, ..OFF }))
            .collect();
        for (x, y) in pixels() {
            if (12..244).contains(&x) && (12..244).contains(&y) {
                let [_, g, _, alpha] = image.rgba(x, y);
                let least = alone.iter().map(|i| i.red(x, y)).fold(0.0, f32::max);
                assert!(
                    alpha == 255 && g > 20 && image.red(x, y) >= least - 1.0,
                    "k {k} power {power} at ({x},{y}): {:?} under {least}, {:?}",
                    image.rgba(x, y),
                    list.iter().map(|l| (l.rect, l.params)).collect::<Vec<_>>()
                );
            }
        }
        cases += 1;
    }
    assert_eq!(cases, 60);
}

#[test]
fn a_pair_bulges_by_at_most_a_quarter_of_the_distance() {
    let rig = Rig::new();
    let mut seed = 11;
    let mut outside = 0;
    for _ in 0..150 {
        let list = [random_lens(&mut seed), random_lens(&mut seed)];
        if list.iter().any(|l| l.params[1] <= 0.002) {
            continue;
        }
        let k = pick(&mut seed, &[0.3, 8.0, 32.0, 64.0]);
        let image = rig.render(flat(), &list, merged(k, 3));
        for (x, y) in pixels() {
            let p = [x as f32 + 0.5, y as f32 + 0.5];
            if (12..244).contains(&x)
                && (12..244).contains(&y)
                && list.iter().all(|&l| sdf(p, l) > k / 4.0 + 0.8)
            {
                assert_eq!(image.red(x, y), 0.0, "k {k} at ({x},{y})");
                outside += 1;
            }
        }
    }
    assert!(outside > 100_000, "{outside}");
}

/// Every order of two outsiders (`o`) among three members (`m`).
#[test]
fn outsiders_interleaved_with_members_stay_in_slot_order() {
    let rig = Rig::new();
    let green = [0.0, 1.0, 0.0, 0.8];
    let members = [
        red(100.0, 120.0, 1.0),
        red(140.0, 128.0, 0.7),
        red(180.0, 136.0, 1.0),
    ];
    let outsiders = [
        lens([120.0, 130.0], [20.0, 40.0], 0.9, green),
        lens([160.0, 126.0], [24.0, 36.0], 0.5, green),
    ];
    let mut cases = 0;
    for places in 0u32..32 {
        if places.count_ones() != 3 {
            continue;
        }
        let (mut m, mut o) = (members.iter(), outsiders.iter());
        let list: Vec<GpuLens> = (0..5)
            .map(|i| {
                *if places & (1 << i) != 0 {
                    m.next()
                } else {
                    o.next()
                }
                .expect("lens")
            })
            .collect();
        // The same list with the members side by side where the first one stands.
        let first = places.trailing_zeros() as usize;
        let mut together: Vec<GpuLens> = outsiders[..first].to_vec();
        together.extend(members);
        together.extend(&outsiders[first..]);
        let got = rig.render(rich(), &list, merged(32.0, places));
        let want = rig.render(rich(), &together, merged(32.0, 7 << first));
        assert!(got == want, "{places:05b}: {:?}", got.worst(&want));
        cases += 1;
    }
    assert_eq!(cases, 10);
}

#[test]
fn a_faint_member_leaves_the_solid_lens_alone() {
    let rig = Rig::new();
    let solid = red(110.0, 128.0, 1.0);
    let mut bad = Vec::new();
    for look in [flat(), rich()] {
        let without = rig.render(look, &[solid], OFF);
        for k in [0.0005, 0.001, 0.3, 0.5] {
            for (center, half) in FADES {
                for tint in [RED, [0.0, 1.0, 0.0, 1.0]] {
                    let list = [solid, lens(center, half, 0.003, tint)];
                    for list in [list, [list[1], list[0]]] {
                        let worst = rig.render(look, &list, merged(k, 3)).worst(&without);
                        if worst.0 > 1 {
                            bad.push((k, center, tint[1], worst));
                        }
                    }
                }
            }
        }
    }
    assert!(bad.is_empty(), "k, centre, green, (change, x, y): {bad:?}");
}

// Attack: many inputs against answers taken from the written rule.

/// Centres inside, on the rim of, beside and far from the lens at (110, 128).
fn around(seed: &mut u64) -> [f32; 2] {
    [
        [80 + roll(seed, 61), 102 + roll(seed, 53)],
        [50 + roll(seed, 150), 60 + roll(seed, 140)],
    ][roll(seed, 2) as usize]
        .map(|v| v as f32)
}

fn any_lens(seed: &mut u64, sizes: &[f32], opacity: f32, tint: [f32; 4]) -> GpuLens {
    let half = [pick(seed, sizes), pick(seed, sizes)];
    let mut l = lens(around(seed), half, opacity, tint);
    l.params[0] = 20f32.min(half[0].min(half[1]));
    l
}

#[test]
fn attack_the_image_follows_the_rule() {
    let rig = Rig::new();
    let full = rig
        .render(flat(), &[red(128.0, 128.0, 1.0)], OFF)
        .red(128, 128);
    let mut seed = 23;
    let mut bad = Vec::new();
    let mut cases = 0;
    for case in 0..150 {
        let count = 2 + roll(&mut seed, 5) as usize;
        let shared = pick(&mut seed, &[0.0021, 0.3, 0.6, 1.0]);
        let list: Vec<GpuLens> = (0..count)
            .map(|_| {
                let opacity = if case % 3 == 0 {
                    shared
                } else {
                    pick(&mut seed, &[0.0021, 0.02, 0.3, 0.7, 0.98, 1.0])
                };
                any_lens(&mut seed, &[1.0, 6.0, 18.0, 30.0, 47.5], opacity, RED)
            })
            .collect();
        let k = pick(&mut seed, &[0.0005, 0.001, 0.3, 1.0, 8.0, 32.0, 64.0]);
        let image = rig.render(flat(), &list, merged(k, 0xFFFF));
        for (x, y) in pixels() {
            if !(12..244).contains(&x) || !(12..244).contains(&y) {
                continue;
            }
            let p = [x as f32 + 0.5, y as f32 + 0.5];
            let alpha = group_alpha(p, k, &list);
            let ok = (image.red(x, y) - alpha * full).abs() <= 3.0;
            // Bare pane: only the strongest contact shadow darkens the grey.
            let mut shade_ok = true;
            if alpha == 0.0 {
                let contact = |d: f32, op: f32| (-(d.max(0.0) / 10.0).powi(2) * 2.0).exp() * op;
                let (mut d, mut op) = (0.0f32, 0.0f32);
                let mut shade = 0.0f32;
                for (i, l) in list.iter().enumerate() {
                    let ob = l.params[1];
                    let top = near_top(*l, k, &list);
                    let db = sdf(p, *l) + (top - ob) / top * (l.rect[2].min(l.rect[3]) + k + 2.0);
                    shade = shade.max(contact(db, ob));
                    let h = if i == 0 {
                        1.0
                    } else if k < 0.001 {
                        f32::from(u8::from(db < d))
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
                let shade = shade.max(contact(d, op)) * 0.18;
                let want = 128.0 * (1.0 - shade);
                shade_ok = (f32::from(image.rgba(x, y)[1]) - want).abs() <= 1.5;
            }
            if !ok || !shade_ok {
                bad.push((case, k, x, y, image.rgba(x, y), alpha));
                break;
            }
        }
        cases += 1;
    }
    assert_eq!(cases, 150);
    assert!(bad.is_empty(), "case, k, at, got, alpha: {bad:?}");
}

#[test]
fn attack_faint_members_of_every_size() {
    let rig = Rig::new();
    let green = [0.0, 1.0, 0.0, 1.0];
    let mut seed = 31;
    let mut bad = Vec::new();
    for (opacity, limit) in [(0.02, 8), (0.003, 1)] {
        for half in [[30.0, 30.0], [50.0, 16.0], [30.0, 26.0]] {
            let solid = lens([110.0, 128.0], half, 1.0, RED);
            for look in [flat(), rich()] {
                let without = rig.render(look, &[solid], OFF);
                for case in 0..60 {
                    let count = [1, 1, 1, 15][case % 4];
                    let mut list = vec![solid];
                    for _ in 0..count {
                        let tint = [RED, green][roll(&mut seed, 2) as usize];
                        list.push(any_lens(
                            &mut seed,
                            &[1.0, 6.0, 18.0, 30.0, 47.5, 90.0, 140.0],
                            opacity,
                            tint,
                        ));
                    }
                    let k = if opacity > 0.01 {
                        pick(&mut seed, &[1.0, 8.0, 32.0, 64.0])
                    } else {
                        pick(&mut seed, &[0.0005, 0.001, 0.3, 0.5])
                    };
                    let image = rig.render(look, &list, merged(k, 0xFFFF));
                    // A faint lens may show by itself where it is, as it would unmerged.
                    let worst = image.worst(&without);
                    if worst.0 > limit && count == 1 {
                        bad.push((opacity, k, half, list[1].rect, worst));
                    }
                    let many = if opacity > 0.01 { 32 } else { 4 };
                    if count == 15 && worst.0 > many {
                        bad.push((opacity, k, half, [15.0; 4], worst));
                    }
                }
            }
        }
    }
    bad.truncate(8);
    assert!(
        bad.is_empty(),
        "opacity, k, solid, member, (change, x, y): {bad:?}"
    );
}

/// The farthest a covered or uncovered pixel lies from where its state was before, and where.
fn moved(before: &[bool], now: &[bool]) -> (f32, u32, u32) {
    let mut worst = (0.0, 0, 0);
    for (x, y) in pixels() {
        let i = (y * SIZE + x) as usize;
        if now[i] == before[i] {
            continue;
        }
        let set = if now[i] { before } else { now };
        let distance = (-24i32..=24)
            .flat_map(|dy| (-24i32..=24).map(move |dx| (dx, dy)))
            .filter(|(dx, dy)| {
                set[((y as i32 + dy) as u32 * SIZE + (x as i32 + dx) as u32) as usize]
            })
            .map(|(dx, dy)| (dx as f32).hypot(dy as f32))
            .fold(f32::INFINITY, f32::min);
        if distance > worst.0 {
            worst = (distance, x, y);
        }
    }
    worst
}

#[test]
fn attack_the_outline_with_members_on_or_in_the_solid_lens() {
    let rig = Rig::new();
    let solid = red(110.0, 128.0, 1.0);
    let full = rig.render(flat(), &[solid], OFF).red(110, 128);
    let mut seed = 41;
    let mut bad = Vec::new();
    let mut cases = 0;
    while cases < 40 {
        let b = any_lens(&mut seed, &[6.0, 14.0, 26.0, 30.0, 47.5], 1.0, RED);
        if sdf([b.rect[0], b.rect[1]], solid) > 0.0 {
            continue;
        }
        cases += 1;
        // A step of 0.02 at k = 64 moves the member's outline, and half a pixel for reading it.
        let reach = (b.rect[2].min(b.rect[3]) + 64.0 + 2.0) * 0.02 + 0.5;
        let covered = |opacity: f32| -> Vec<bool> {
            let mut b = b;
            b.params[1] = opacity;
            let image = rig.render(flat(), &[solid, b], merged(64.0, 3));
            let least = if opacity == 0.0 { 0.5 } else { opacity * 0.5 } * full;
            pixels().map(|(x, y)| image.red(x, y) >= least).collect()
        };
        let mut before = covered(0.0);
        for step in 1..=50 {
            let now = covered(step as f32 / 50.0);
            let (whole, x, y) = moved(&before, &now);
            // A closing neck has no constant speed limit, but it is no jump: it takes
            // several parts of the step, so none of them holds most of the movement.
            if whole > reach {
                let mut last = before;
                for part in 1..=8 {
                    let next = covered((8 * (step - 1) + part) as f32 / 400.0);
                    let (got, ..) = moved(&last, &next);
                    if !whole.is_finite() || got > whole / 2.0 + 0.5 {
                        bad.push((b.rect, step, part, x, y, got, whole));
                        break;
                    }
                    last = next;
                }
            }
            before = now;
        }
    }
    assert!(
        bad.is_empty(),
        "member, step, part, x, y, moved in the part, in the step: {bad:?}"
    );
}
