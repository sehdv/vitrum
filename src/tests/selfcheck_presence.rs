//! GPU readback checks for presence and the frost gradient.

use super::*;
use crate::d3d::D3dContext;
use crate::liquid::{FrostFade, LiquidParams};
use crate::look::{GlassPreset, LookParams};
use crate::types::TextureRegion;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE, D3D11_SUBRESOURCE_DATA,
    D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT, ID3D11ShaderResourceView, ID3D11Texture2D,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};

const SIZE: u32 = 256;
const HALF: f32 = 100.0;
const RADIUS: f32 = 20.0;

/// A triangle wave of 16 px: at most 32/255 per px. The limits of 2/255 near
/// presence 0 and 24/255 per step only hold on a backdrop this gentle; on hard
/// edges the remaining sub-pixel shift alone exceeds them.
fn ramp(v: u32) -> u8 {
    let t = v % 16;
    (t.min(16 - t) * 32).min(255) as u8
}

fn backdrop(x: u32, y: u32) -> [u8; 4] {
    [ramp((x + y) / 2), ramp(y), ramp(x), 255]
}

/// Half as steep, for the step test: at the rim one step of 0.02 moves the blue
/// sample almost 1 px (relief, refraction and dispersion add up), which is over
/// 24/255 on the ramp above.
fn gentle(x: u32, y: u32) -> [u8; 4] {
    let wave = |v: u32| {
        let t = v % 32;
        (t.min(32 - t) * 16).min(255) as u8
    };
    [wave((x + y) / 2), wave(y), wave(x), 255]
}

fn grey(_: u32, _: u32) -> [u8; 4] {
    [128, 128, 128, 255]
}

#[derive(Clone, Copy)]
struct Scene {
    look: ResolvedLook,
    liquid: LiquidParams,
    surface: [f32; 4],
    shadow: f32,
    sheen: f32,
    lenses: usize,
    opacity: f32,
    /// Each lens' share of `opacity`, so merge members can differ.
    mix: [f32; 3],
    source: fn(u32, u32) -> [u8; 4],
}

fn look() -> ResolvedLook {
    ResolvedLook {
        frost: 0.6,
        tint_rgb: [0.2, 0.5, 0.9],
        tint_alpha: 0.4,
        refraction: 0.8,
        dispersion: 1.0,
        saturation: 1.6,
        rim_light: 0.9,
        grain: 0.08,
        ..LookParams::from_preset(GlassPreset::Frosted).resolve(0.5)
    }
}

fn scene() -> Scene {
    Scene {
        look: look(),
        liquid: LiquidParams {
            merge_px: 24.0,
            ..LiquidParams::default()
        },
        surface: [0.0, 48.0, 1.0, 0.3],
        shadow: 0.5,
        sheen: 1.0,
        lenses: 3,
        opacity: 1.0,
        mix: [1.0; 3],
        source: backdrop,
    }
}

impl Scene {
    fn at(mut self, presence: f32) -> Self {
        self.liquid.presence = presence;
        self
    }

    fn pattern(mut self, id: u32) -> Self {
        self.surface[0] = id as f32;
        self
    }

    /// Presence 1 with every listed value scaled by `m` instead.
    fn scaled(mut self, m: f32) -> Self {
        let l = &mut self.look;
        l.frost *= m;
        l.tint_alpha *= m;
        l.refraction *= m;
        l.saturation = l.saturation * m + (1.0 - m);
        l.rim_light *= m;
        l.grain *= m;
        self.shadow *= m;
        self.sheen *= m;
        self.opacity *= m;
        self
    }
}

struct Image(Vec<u8>);

impl Image {
    fn at(&self, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * SIZE + x) * 4) as usize;
        self.0[i..i + 4].try_into().expect("pixel")
    }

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

fn texture(
    ctx: &D3dContext,
    fill: Option<fn(u32, u32) -> [u8; 4]>,
) -> (ID3D11Texture2D, Option<ID3D11ShaderResourceView>) {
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
        BindFlags: if fill.is_some() {
            D3D11_BIND_SHADER_RESOURCE.0 as u32
        } else {
            D3D11_BIND_RENDER_TARGET.0 as u32
        },
        CPUAccessFlags: 0,
        MiscFlags: 0,
    };
    let data: Vec<u8> = fill.map_or_else(Vec::new, |f| {
        (0..SIZE * SIZE)
            .flat_map(|i| f(i % SIZE, i / SIZE))
            .collect()
    });
    let init = D3D11_SUBRESOURCE_DATA {
        pSysMem: data.as_ptr().cast(),
        SysMemPitch: SIZE * 4,
        SysMemSlicePitch: 0,
    };
    let (mut tex, mut srv) = (None, None);
    // SAFETY: `data` holds SIZE x SIZE BGRA texels when given, and only a texture
    // with the shader-resource flag gets a view.
    unsafe {
        ctx.device
            .CreateTexture2D(&desc, fill.map(|_| &raw const init), Some(&mut tex))
            .expect("texture");
        if fill.is_some() {
            ctx.device
                .CreateShaderResourceView(tex.as_ref().expect("texture"), None, Some(&mut srv))
                .expect("view");
        }
    }
    (tex.expect("texture"), srv)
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

    fn render(&self, s: Scene) -> Image {
        let src = texture(&self.ctx, Some(s.source)).1.expect("source");
        // What a blur of the fine ramps looks like: nearly one colour.
        let blur = texture(&self.ctx, Some(|_, _| [180, 140, 90, 255]))
            .1
            .expect("blur");
        let dst = texture(&self.ctx, None).0;
        let mut rtv = None;
        // SAFETY: `dst` has the render-target flag.
        unsafe {
            self.ctx
                .device
                .CreateRenderTargetView(&dst, None, Some(&mut rtv))
        }
        .expect("target view");

        let mut lenses = [GpuLens::default(); MAX_LENSES];
        // Two that merge and one far enough away to stay alone.
        let centers = [[90.0, 100.0], [146.0, 104.0], [128.0, 190.0]];
        // Past three, further lenses pile up on the same places.
        for (i, lens) in lenses.iter_mut().take(s.lenses).enumerate() {
            let [x, y] = centers[i % 3];
            *lens = GpuLens {
                rect: [x, y, 26.0, 22.0],
                params: [20.0, s.opacity * s.mix[i % 3], 1.1, 1.0],
                tint: [1.0, 0.2, 0.1, 0.3],
            };
        }
        let constants = GlassConstants::build(
            (SIZE, SIZE),
            [0.0, 0.0, 1.0, 1.0],
            ResolvedShape {
                center: [128.0, 128.0],
                half_size: [HALF, HALF],
                corner_radius: RADIUS,
                squircle_power: 2.0,
                bevel_width: 14.0,
            },
            DropShadow {
                opacity: s.shadow,
                blur_px: 12.0,
                offset_y_px: 6.0,
            },
            s.look,
            lenses,
            s.lenses as u32,
            Some([100.0, 90.0]),
            s.sheen,
            0.0,
        )
        .with_surface(s.surface)
        .with_liquid(
            s.liquid
                .to_gpu(if s.liquid.merge_px > 0.0 { 0xFFFF } else { 0 }),
        );
        self.pipeline
            .draw(
                &self.ctx.context,
                &rtv.expect("target view"),
                &src,
                &blur,
                (SIZE, SIZE),
                &constants,
            )
            .expect("draw");
        Image(
            self.ctx
                .readback_region_bgra(
                    &dst,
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

/// Pixels the pane covers fully.
fn inside() -> impl Iterator<Item = (u32, u32)> {
    (0..SIZE * SIZE)
        .map(|i| (i % SIZE, i / SIZE))
        .filter(|&(x, y)| {
            let q = [x, y].map(|v| (v as f32 + 0.5 - 128.0).abs() - (HALF - RADIUS));
            let out = q[0].max(0.0).hypot(q[1].max(0.0));
            out + q[0].max(q[1]).min(0.0) - RADIUS <= -0.75
        })
}

#[test]
fn no_presence_draws_nothing() {
    let rig = Rig::new();
    for id in 0..=10 {
        for merge_px in [0.0, 24.0] {
            let mut s = scene().pattern(id).at(0.0);
            s.liquid.merge_px = merge_px;
            let img = rig.render(s);
            assert!(
                img.0.iter().all(|&v| v == 0),
                "pattern {id} merge {merge_px}"
            );
        }
    }
}

#[test]
fn partial_presence_equals_scaled_values() {
    let rig = Rig::new();
    for (lenses, merge_px) in [(0, 0.0), (3, 0.0), (3, 24.0)] {
        for m in [0.25, 0.5, 0.8] {
            let mut s = scene();
            s.lenses = lenses;
            s.liquid.merge_px = merge_px;
            let worst = rig.render(s.at(m)).worst(&rig.render(s.scaled(m)));
            assert!(
                worst.0 <= 1,
                "{lenses} lenses, merge {merge_px}, m {m}: {worst:?}"
            );
        }
    }
}

#[test]
fn relief_shift_is_scaled_once() {
    let rig = Rig::new();
    for id in 1..=10 {
        for m in [0.25, 0.5, 0.8] {
            let mut s = scene().pattern(id);
            s.look.rim_light = 0.0; // no relief light
            if m < 0.55 {
                s.look.frost = 0.0; // no blur, so no fold, which fades in a way of its own
            }
            let mut by_hand = s.scaled(m);
            by_hand.surface[2] *= m;
            let worst = rig.render(s.at(m)).worst(&rig.render(by_hand));
            assert!(worst.0 <= 1, "pattern {id}, m {m}: {worst:?}");
        }
    }
}

#[test]
fn relief_light_is_scaled_once() {
    let rig = Rig::new();
    let mut s = scene();
    s.look = ResolvedLook {
        frost: 0.0,
        tint_alpha: 0.0,
        refraction: 0.0,
        saturation: 1.0,
        rim_light: 1.0,
        grain: 0.0,
        ..look()
    };
    (s.lenses, s.sheen, s.source) = (0, 0.0, grey);
    for id in 1..=10 {
        let light = |m: f32| {
            let with = rig.render(s.pattern(id).at(m));
            let without = rig.render(s.at(m));
            inside()
                .map(|(x, y)| {
                    let (a, b) = (with.at(x, y)[1], without.at(x, y)[1]);
                    (a < 255 && b < 255).then(|| f32::from(a) - f32::from(b))
                })
                .collect::<Vec<_>>()
        };
        let full = light(1.0);
        assert!(full.iter().flatten().any(|v| v.abs() > 8.0), "pattern {id}");
        for m in [0.25, 0.5] {
            for (part, whole) in light(m).iter().zip(&full) {
                if let (Some(part), Some(whole)) = (part, whole) {
                    let want = whole * m;
                    assert!(
                        (part - want).abs() <= 1.5,
                        "pattern {id}, m {m}: {part} {want}"
                    );
                }
            }
        }
    }
}

#[test]
fn almost_no_presence_shows_the_capture() {
    let rig = Rig::new();
    for id in 0..=10 {
        for (lenses, merge_px) in [(0, 0.0), (3, 0.0), (3, 24.0)] {
            let mut s = scene().pattern(id).at(0.001);
            s.lenses = lenses;
            s.liquid.merge_px = merge_px;
            let img = rig.render(s);
            for (x, y) in inside() {
                let (got, want) = (img.at(x, y), backdrop(x, y));
                assert!(
                    got.iter().zip(want).all(|(a, b)| a.abs_diff(b) <= 2),
                    "pattern {id}, {lenses} lenses at {x},{y}: {got:?} {want:?}"
                );
            }
        }
    }
}

#[test]
fn presence_has_no_jumps() {
    let rig = Rig::new();
    let mut s = scene();
    s.source = gentle;
    for id in 0..=10 {
        let mut last = rig.render(s.pattern(id).at(0.001));
        for step in 1..=50 {
            let m = (0.001 + 0.02 * step as f32).min(1.0);
            let next = rig.render(s.pattern(id).at(m));
            let worst = next.worst(&last);
            assert!(worst.0 <= 24, "pattern {id}, m {m}: {worst:?}");
            last = next;
        }
    }
}

#[test]
fn partial_presence_keeps_the_pane_alpha() {
    let rig = Rig::new();
    let mut s = scene();
    s.shadow = 0.0;
    let full = rig.render(s);
    for m in [0.001, 0.25, 0.5, 0.8] {
        let img = rig.render(s.at(m));
        let alpha = |i: &Image| i.0.iter().skip(3).step_by(4).copied().collect::<Vec<_>>();
        assert!(alpha(&img) == alpha(&full), "m {m}");
    }
}

fn faded(mut s: Scene, start: [f32; 2], end: [f32; 2]) -> Scene {
    s.liquid.frost_fade = Some(FrostFade { start, end });
    s
}

#[test]
fn frost_follows_the_gradient() {
    let rig = Rig::new();
    let mut s = scene();
    s.lenses = 0;
    let fades = [
        ([0.5, 0.1], [0.5, 0.9]),
        ([0.5, 0.9], [0.5, 0.1]),
        ([0.2, 0.5], [0.7, 0.5]),
        ([0.2, 0.2], [0.8, 0.7]),
    ];
    for m in [0.5, 1.0] {
        for (start, end) in fades {
            let img = rig.render(faded(s, start, end).at(m));
            let d = [end[0] - start[0], end[1] - start[1]];
            for at in [20_u32, 50, 100, 128, 160, 200, 235] {
                let (x, y) = (at, 40 + at * 2 / 3);
                let uv = [x, y].map(|v| (v as f32 + 0.5) / SIZE as f32);
                let t = (((uv[0] - start[0]) * d[0] + (uv[1] - start[1]) * d[1])
                    / (d[0] * d[0] + d[1] * d[1]))
                    .clamp(0.0, 1.0);
                let mut uniform = s.at(m);
                uniform.look.frost *= t * t * (3.0 - 2.0 * t);
                let want = rig.render(uniform).at(x, y);
                let got = img.at(x, y);
                assert!(
                    got.iter().zip(want).all(|(a, b)| a.abs_diff(b) <= 1),
                    "{start:?}-{end:?}, m {m} at {x},{y}: {got:?} {want:?}"
                );
            }
        }
    }
}

#[test]
fn lenses_keep_the_look_frost_under_a_gradient() {
    let rig = Rig::new();
    let mut s = scene();
    s.liquid.merge_px = 0.0;
    for m in [0.5, 1.0] {
        // No frost anywhere on the pane; at m 1 the lenses cover what lies below.
        let img = rig.render(faded(s, [0.5, 2.0], [0.5, 3.0]).at(m));
        let plain = rig.render(s.at(m));
        let mut clear = s.at(m);
        clear.look.frost = 0.0;
        let unfrosted = rig.render(clear);
        let center = (146, 104);
        assert_ne!(
            img.at(center.0, center.1),
            unfrosted.at(center.0, center.1),
            "m {m}"
        );
        if m >= 1.0 {
            assert_eq!(img.at(center.0, center.1), plain.at(center.0, center.1));
        }
    }
}

// Attack: many looks, lens layouts and gradients.

/// Every preset on a dark, middle and bright backdrop, then all sliders at the
/// top and all at the bottom.
fn looks() -> Vec<(String, ResolvedLook)> {
    use GlassPreset::{Acrylic, Crystal, Frosted, LightFrost, Liquid, Obsidian};
    let mut all = Vec::new();
    for preset in [Liquid, Frosted, Crystal, Obsidian, Acrylic, LightFrost] {
        for luma in [0.0, 0.5, 1.0] {
            let look = LookParams::from_preset(preset).resolve(luma);
            all.push((format!("{preset:?} {luma}"), look));
        }
    }
    let top = ResolvedLook {
        frost: 1.0,
        tint_alpha: 1.0,
        refraction: 1.0,
        dispersion: 1.0,
        saturation: 2.0,
        rim_light: 1.0,
        grain: 0.25,
        ..look()
    };
    let bottom = ResolvedLook {
        frost: 0.0,
        tint_alpha: 0.0,
        refraction: 0.0,
        dispersion: 0.0,
        saturation: 0.0,
        rim_light: 0.0,
        grain: 0.0,
        ..look()
    };
    all.push(("top".into(), top));
    all.push(("bottom".into(), bottom));
    assert_eq!(all.len(), 20);
    all
}

/// Lens count, merge distance and opacity shares.
const LAYOUTS: [(usize, f32, [f32; 3]); 5] = [
    (0, 0.0, [1.0; 3]),
    (3, 0.0, [1.0, 0.6, 0.3]),
    (3, 64.0, [1.0, 0.6, 0.3]),
    (16, 0.0, [1.0; 3]),
    (16, 24.0, [0.4, 1.0, 0.7]),
];

fn layout(mut s: Scene, (lenses, merge_px, mix): (usize, f32, [f32; 3])) -> Scene {
    (s.lenses, s.liquid.merge_px, s.mix) = (lenses, merge_px, mix);
    s
}

#[test]
fn attack_nothing_and_almost_nothing() {
    let rig = Rig::new();
    let mut cases = 0;
    for (n, (name, look)) in looks().into_iter().enumerate() {
        for (l, shares) in LAYOUTS.into_iter().enumerate() {
            let mut s = layout(scene(), shares).pattern((n + l) as u32 % 11);
            s.look = look;
            s.shadow = 1.0;
            s.liquid.corner_radii = Some([RADIUS; 4]);
            let s = faded(s, [0.5, 0.0], [0.5, 1.0]);
            for m in [0.0, -0.0] {
                let img = rig.render(s.at(m));
                assert!(img.0.iter().all(|&v| v == 0), "{name}, layout {l}, m {m}");
            }
            for m in [1e-7, 1e-4, 0.001] {
                let img = rig.render(s.at(m));
                for (x, y) in inside() {
                    let (got, want) = (img.at(x, y), backdrop(x, y));
                    assert!(
                        got.iter().zip(want).all(|(a, b)| a.abs_diff(b) <= 2),
                        "{name}, layout {l}, m {m} at {x},{y}: {got:?} {want:?}"
                    );
                }
                cases += 1;
            }
        }
    }
    assert_eq!(cases, 300);
}

#[test]
fn attack_partial_presence_over_looks_and_layouts() {
    let rig = Rig::new();
    let mut failed = Vec::new();
    for (name, look) in looks() {
        for (l, shares) in LAYOUTS.into_iter().enumerate() {
            let mut s = layout(scene(), shares);
            s.look = look;
            for m in [0.013, 0.37, 0.99] {
                let worst = rig.render(s.at(m)).worst(&rig.render(s.scaled(m)));
                if worst.0 > 1 {
                    failed.push(format!("{name}, layout {l}, m {m}: {worst:?}"));
                }
            }
        }
    }
    assert!(
        failed.is_empty(),
        "{} cases: {:?}",
        failed.len(),
        &failed[..1]
    );
}

#[test]
fn attack_steps_over_looks_and_gradient() {
    let rig = Rig::new();
    let mut failed = Vec::new();
    for (n, (name, look)) in looks().into_iter().enumerate() {
        for id in [n as u32 % 11, (n as u32 + 5) % 11] {
            let mut s = scene().pattern(id);
            (s.look, s.source, s.shadow) = (look, gentle, 1.0);
            s.mix = [1.0, 0.6, 0.3];
            if n % 2 == 0 {
                s = faded(s, [0.5, 0.0], [0.5, 1.0]);
            }
            let mut last = rig.render(s.at(0.001));
            let mut largest = ((0, 0, 0), 0.0);
            for step in 1..=50 {
                let m = (0.001 + 0.02 * step as f32).min(1.0);
                let next = rig.render(s.at(m));
                let worst = next.worst(&last);
                if worst.0 > largest.0.0 {
                    largest = (worst, m);
                }
                last = next;
            }
            if largest.0.0 > 24 {
                failed.push(format!("{name}, pattern {id}: {largest:?}"));
            }
        }
    }
    assert!(failed.is_empty(), "{} cases: {failed:?}", failed.len());
}

/// Pixels well inside one of the three lens places.
fn lens_cores() -> impl Iterator<Item = (u32, u32)> {
    [(90, 100), (146, 104), (128, 190)]
        .into_iter()
        .flat_map(|(cx, cy)| {
            (cy - 8..=cy + 8).flat_map(move |y| (cx - 8..=cx + 8).map(move |x| (x, y)))
        })
}

#[test]
fn attack_gradient_edges() {
    let rig = Rig::new();
    let mut failed = Vec::new();
    for (name, look) in looks() {
        let mut s = scene();
        s.look = look;
        s.lenses = 0;
        let plain = rig.render(s);
        let mut clear = s;
        clear.look.frost = 0.0;
        let clear_img = rig.render(clear);
        // Wholly passed, not yet begun, and on a look without frost.
        let passed = rig.render(faded(s, [0.5, -2.0], [0.5, -1.0]));
        let not_begun = rig.render(faded(s, [2.0, 0.5], [3.0, 0.5]));
        let no_frost = rig.render(faded(clear, [0.0, 0.0], [1.0, 1.0]));
        // The shortest gradient that is kept is a hard split.
        let split = rig.render(faded(s, [0.5, 0.5], [0.5, 0.5011]));
        for (what, got, want) in [
            ("passed", &passed, &plain),
            ("not begun", &not_begun, &clear_img),
            ("no frost", &no_frost, &clear_img),
        ] {
            if got.0 != want.0 {
                failed.push(format!("{name}, {what}: {:?}", got.worst(want)));
            }
        }
        for (x, y) in inside().filter(|&(_, y)| !(126..=130).contains(&y)) {
            let want = if y < 128 { &clear_img } else { &plain };
            if split.at(x, y) != want.at(x, y) {
                failed.push(format!("{name}, split at {x},{y}"));
                break;
            }
        }
        // Outside the pane nothing changes, nor does any alpha.
        let same_outside = (0..SIZE).all(|i| split.at(i, 240) == plain.at(i, 240))
            && split
                .0
                .iter()
                .skip(3)
                .step_by(4)
                .eq(plain.0.iter().skip(3).step_by(4));
        if !same_outside {
            failed.push(format!("{name}, outside or alpha"));
        }
        // Solid lenses, apart and merged, keep the look's frost.
        for merge_px in [0.0, 64.0] {
            let mut s = s;
            (s.lenses, s.liquid.merge_px) = (3, merge_px);
            let a = rig.render(s);
            let b = rig.render(faded(s, [2.0, 0.5], [3.0, 0.5]));
            if !lens_cores().all(|(x, y)| a.at(x, y) == b.at(x, y)) {
                failed.push(format!("{name}, lenses at merge {merge_px}"));
            }
        }
    }
    assert!(failed.is_empty(), "{} cases: {failed:?}", failed.len());
}
