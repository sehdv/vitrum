//! GPU readback checks for the tint of a merged shape.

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
const MID: f32 = 128.0;
const HALF: [f32; 2] = [30.0, 26.0];
const STRENGTHS: [f32; 3] = [0.002, 0.4, 1.0];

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

    /// A clear pane over a grey page; `k` of 0 leaves the lenses apart.
    fn render(&self, page: u8, list: &[GpuLens], k: f32) -> Image {
        let data = [page, page, page, 255].repeat((SIZE * SIZE) as usize);
        let look = ResolvedLook {
            frost: 0.0,
            tint_rgb: [0.0; 3],
            tint_alpha: 0.0,
            refraction: 0.0,
            dispersion: 0.0,
            saturation: 1.0,
            rim_light: 0.0,
            grain: 0.0,
            ..LookParams::from_preset(GlassPreset::Liquid).resolve(0.5)
        };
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
                merge_px: k,
                ..LiquidParams::default()
            }
            .to_gpu(if k > 0.0 { 0xFFFF } else { 0 }),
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

fn lens(x: f32, tint: [f32; 4]) -> GpuLens {
    GpuLens {
        rect: [x, MID, HALF[0], HALF[1]],
        params: [20.0, 1.0, 1.0, 1.0],
        tint,
    }
}

/// Two lenses side by side, `gap` apart.
fn pair(gap: f32, tints: [[f32; 4]; 2]) -> [GpuLens; 2] {
    let off = HALF[0] + gap / 2.0;
    [lens(MID - off, tints[0]), lens(MID + off, tints[1])]
}

fn with_strength([r, g, b]: [f32; 3], s: f32) -> [f32; 4] {
    [r, g, b, s]
}

const COLOURS: [[f32; 3]; 4] = [
    [0.0, 0.0, 0.0],
    [1.0, 1.0, 1.0],
    [0.9, 0.1, 0.2],
    [0.1, 0.4, 1.0],
];

#[test]
fn the_colour_of_a_clear_lens_never_shows() {
    let rig = Rig::new();
    let mut wrong = Vec::new();
    for k in [12.0, 32.0, 64.0] {
        for gap in [-10.0, 0.0, k / 4.0] {
            for s in STRENGTHS {
                for tinted in &COLOURS[1..] {
                    for swap in [false, true] {
                        let image = |clear: [f32; 3]| {
                            let mut tints = [with_strength(clear, 0.0), with_strength(*tinted, s)];
                            if swap {
                                tints.reverse();
                            }
                            rig.render(128, &pair(gap, tints), k)
                        };
                        let want = image(*tinted);
                        for clear in COLOURS {
                            let worst = image(clear).worst(&want);
                            if worst.0 > 1 {
                                wrong.push((k, gap, s, *tinted, clear, swap, worst));
                            }
                        }
                    }
                }
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "{}: {:?}",
        wrong.len(),
        &wrong[..wrong.len().min(6)]
    );
}

#[test]
fn a_clear_and_a_white_lens_leave_no_dark_band() {
    let rig = Rig::new();
    let (clear, white) = ([0.0; 4], [1.0, 1.0, 1.0, 0.8]);
    for k in [12.0, 32.0, 64.0] {
        for gap in [-10.0, 0.0, k / 4.0] {
            for tints in [[clear, white], [white, clear]] {
                let list = pair(gap, tints);
                let tinted = list[usize::from(tints[0] == clear)];
                let core = rig.render(255, &list, 0.0).rgba(tinted.rect[0] as u32, 128);
                assert!(core[1] > 240, "{core:?}");
                let image = rig.render(255, &list, k);
                for x in list[0].rect[0] as u32..=list[1].rect[0] as u32 {
                    let got = image.rgba(x, 128);
                    assert!(
                        (0..3).all(|i| got[i] >= core[i].saturating_sub(2)),
                        "k {k} gap {gap} x {x}: {got:?} darker than {core:?}"
                    );
                }
            }
        }
    }
}

/// Lenses on one spot fold by known weights: a half, then three eighths.
fn folded(tints: &[[f32; 4]]) -> [f32; 4] {
    let k = 32.0_f32;
    let (mut dist, mut s) = (0.0_f32, tints[0][3]);
    let mut paint = [0, 1, 2].map(|i| tints[0][i] * s);
    for tint in &tints[1..] {
        let h = (0.5 + 0.5 * dist / k).clamp(0.0, 1.0);
        dist += -dist * h - k * h * (1.0 - h);
        s += (tint[3] - s) * h;
        paint = [0, 1, 2].map(|i| paint[i] + (tint[i] * tint[3] - paint[i]) * h);
    }
    let [r, g, b] = paint.map(|p| p / s.max(1e-6));
    [r, g, b, s]
}

#[test]
fn a_colour_counts_as_much_as_its_lens_shows_it() {
    let rig = Rig::new();
    let [_, white, red, blue] = COLOURS;
    let strengths = [0.0, 0.2, 0.5, 0.8, 1.0];
    let mut wrong = Vec::new();
    for page in [255, 128, 20] {
        for a in strengths {
            for b in strengths {
                for third in [None, Some(0.0), Some(0.6)] {
                    let mut tints = vec![with_strength(red, a), with_strength(blue, b)];
                    tints.extend(third.map(|c| with_strength(white, c)));
                    let list: Vec<GpuLens> = tints.iter().map(|&t| lens(MID, t)).collect();
                    let got = rig.render(page, &list, 32.0).rgba(128, 128);
                    let one = lens(MID, folded(&tints));
                    let want = rig.render(page, &[one], 0.0).rgba(128, 128);
                    if (0..3).any(|i| got[i].abs_diff(want[i]) > 2) {
                        wrong.push((page, a, b, third, got, want));
                    }
                }
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "{}: {:?}",
        wrong.len(),
        &wrong[..wrong.len().min(6)]
    );
}

#[test]
fn one_lens_or_one_tint_keeps_its_picture() {
    let rig = Rig::new();
    for colour in COLOURS {
        for s in [0.0, 0.002, 0.4, 1.0] {
            let tint = with_strength(colour, s);
            let alone = rig.render(128, &[lens(MID, tint)], 0.0);
            let merged = rig.render(128, &[lens(MID, tint)], 32.0);
            assert!(alone == merged, "{tint:?}: {:?}", alone.worst(&merged));
            for count in [2, 3] {
                let stack = rig.render(128, &vec![lens(MID, tint); count], 32.0);
                assert_eq!(
                    stack.rgba(128, 128),
                    alone.rgba(128, 128),
                    "{tint:?} x{count}"
                );
            }
            let list = pair(8.0, [tint, tint]);
            let (apart, joined) = (rig.render(128, &list, 0.0), rig.render(128, &list, 32.0));
            for x in [list[0].rect[0] as u32, 128, list[1].rect[0] as u32] {
                let want = apart.rgba(list[0].rect[0] as u32, 128);
                assert_eq!(joined.rgba(x, 128), want, "{tint:?} at {x}");
            }
        }
    }
}

#[test]
fn two_clear_lenses_of_any_colours_stay_clear() {
    let rig = Rig::new();
    for k in [12.0, 32.0, 64.0] {
        for gap in [-10.0, 0.0, k / 4.0] {
            let image = |a, b| {
                let list = pair(gap, [with_strength(a, 0.0), with_strength(b, 0.0)]);
                rig.render(128, &list, k)
            };
            let want = image(COLOURS[0], COLOURS[0]);
            assert_eq!(want.rgba(128, 128), [128, 128, 128, 255]);
            for a in COLOURS {
                for b in COLOURS {
                    let got = image(a, b);
                    assert!(
                        got == want,
                        "k {k} gap {gap} {a:?} {b:?}: {:?}",
                        got.worst(&want)
                    );
                }
            }
        }
    }
}

/// On the line through both centres the distances are plain, so the weight of every pixel is known.
#[test]
fn attack_every_weight_across_a_bridge() {
    let rig = Rig::new();
    let [_, white, red, blue] = COLOURS;
    let (mut cases, mut wrong) = (0, Vec::new());
    for k in [12.0_f32, 32.0, 64.0] {
        for gap in [-10.0, 0.0, k / 4.0] {
            for (a, b) in [(0.0, 0.8), (0.8, 0.0), (0.2, 1.0), (1.0, 0.2), (0.6, 0.6)] {
                for (left, right) in [(red, blue), (white, red)] {
                    let tints = [with_strength(left, a), with_strength(right, b)];
                    let list = pair(gap, tints);
                    let image = rig.render(255, &list, k);
                    for x in (list[0].rect[0] as u32 + 6..list[1].rect[0] as u32 - 6).step_by(5) {
                        let [da, db] = list.map(|l| (x as f32 + 0.5 - l.rect[0]).abs() - l.rect[2]);
                        let h = (0.5 + 0.5 * (da - db) / k).clamp(0.0, 1.0);
                        // Only where the shape covers the pixel whole.
                        if da + (db - da) * h - k * h * (1.0 - h) > -1.0 {
                            continue;
                        }
                        cases += 1;
                        let s = a + (b - a) * h;
                        let rgb = [0, 1, 2]
                            .map(|i| ((1.0 - h) * a * left[i] + h * b * right[i]) / s.max(1e-6));
                        let one = lens(x as f32, with_strength(rgb, s));
                        let want = rig.render(255, &[one], 0.0).rgba(x, 128);
                        let got = image.rgba(x, 128);
                        if (0..3).any(|i| got[i].abs_diff(want[i]) > 2) {
                            wrong.push((k, gap, a, b, x, got, want));
                        }
                    }
                }
            }
        }
    }
    assert!(cases > 500, "{cases}");
    assert!(
        wrong.is_empty(),
        "{} of {cases}: {:?}",
        wrong.len(),
        &wrong[..wrong.len().min(6)]
    );
}

fn roll(seed: &mut u64, n: u64) -> u64 {
    *seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
    (*seed >> 33) % n
}

fn pick<T: Copy>(seed: &mut u64, from: &[T]) -> T {
    from[roll(seed, from.len() as u64) as usize]
}

/// Whatever the group, colours on lenses of (next to) no strength change nothing.
#[test]
fn attack_random_groups_never_show_an_unused_colour() {
    let rig = Rig::new();
    let mut seed = 5;
    let (mut cases, mut wrong) = (0, Vec::new());
    for case in 0..200 {
        let count = 2 + roll(&mut seed, 15) as usize;
        let colour = pick(&mut seed, &COLOURS);
        let k = pick(&mut seed, &[0.0005, 1.0, 12.0, 32.0, 64.0]);
        let radius = pick(&mut seed, &[20.0, 4.0, 0.0]);
        let list: Vec<GpuLens> = (0..count)
            .map(|_| {
                let clear = roll(&mut seed, 2) == 0;
                let s = if clear {
                    pick(&mut seed, &[0.0, 1e-30, 1e-7])
                } else {
                    pick(&mut seed, &STRENGTHS)
                };
                let rgb = if clear {
                    pick(&mut seed, &COLOURS)
                } else {
                    colour
                };
                let x = 50.0 + roll(&mut seed, 156) as f32;
                let mut l = lens(x, with_strength(rgb, s));
                l.rect[1] = 60.0 + roll(&mut seed, 136) as f32;
                l.params[0] = radius;
                l.params[1] = pick(&mut seed, &[0.02, 0.5, 1.0]);
                l
            })
            .collect();
        let same: Vec<GpuLens> = list
            .iter()
            .map(|l| GpuLens {
                tint: with_strength(colour, l.tint[3]),
                ..*l
            })
            .collect();
        let worst = rig.render(128, &list, k).worst(&rig.render(128, &same, k));
        cases += 1;
        if worst.0 > 1 {
            wrong.push((case, count, k, worst));
        }
    }
    assert_eq!(cases, 200);
    assert!(
        wrong.is_empty(),
        "{}: {:?}",
        wrong.len(),
        &wrong[..wrong.len().min(6)]
    );
}
