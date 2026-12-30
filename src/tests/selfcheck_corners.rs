//! GPU readback checks for per-corner pane radii and the lens corner power.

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
const C: f32 = 128.0;
const BEVEL: f32 = 30.0;

type Paint = fn(u32, u32) -> [u8; 3];

#[derive(Clone, Copy)]
struct Scene {
    paint: Paint,
    look: ResolvedLook,
    center: [f32; 2],
    bevel: f32,
    half: [f32; 2],
    radius: f32,
    power: f32,
    shadow: f32,
    offset: f32,
    lens: Option<GpuLens>,
}

fn scene() -> Scene {
    Scene {
        paint: detailed,
        look: rich(),
        center: [C, C],
        bevel: BEVEL,
        half: [100.0, 80.0],
        radius: 24.0,
        power: 2.0,
        shadow: 0.0,
        offset: 4.0,
        lens: None,
    }
}

/// No tint, highlights, grain, frost or bending: the output is the sampled backdrop.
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

fn bending() -> ResolvedLook {
    ResolvedLook {
        refraction: 1.0,
        ..neutral()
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

fn detailed(x: u32, y: u32) -> [u8; 3] {
    let n = (x / 3 * 37 + y / 5 * 91 + (x / 7) * (y / 2) * 13) % 251;
    [n as u8, (n * 3 % 251) as u8, (x ^ y) as u8]
}

fn lens(center: [f32; 2], half: [f32; 2], radius: f32, tint: [f32; 4]) -> GpuLens {
    GpuLens {
        rect: [center[0], center[1], half[0], half[1]],
        params: [radius, 1.0, 1.0, 1.0],
        tint,
    }
}

#[derive(PartialEq)]
struct Image(Vec<u8>);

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

    /// Renders `scene`; the blur input is the capture itself.
    fn render(&self, s: Scene, adjust: impl Fn(GlassConstants) -> GlassConstants) -> Image {
        let mut data = Vec::new();
        for y in 0..SIZE {
            for x in 0..SIZE {
                let [r, g, b] = (s.paint)(x, y);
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
        let mut lenses = [GpuLens::default(); MAX_LENSES];
        lenses[0] = s.lens.unwrap_or_default();
        let constants = GlassConstants::build(
            (SIZE, SIZE),
            [0.0, 0.0, 1.0, 1.0],
            ResolvedShape {
                center: s.center,
                half_size: s.half,
                corner_radius: s.radius,
                squircle_power: s.power,
                bevel_width: s.bevel,
            },
            DropShadow {
                opacity: s.shadow,
                blur_px: 12.0,
                offset_y_px: s.offset,
            },
            s.look,
            lenses,
            u32::from(s.lens.is_some()),
            None,
            0.0,
            0.0,
        );
        self.pipeline
            .draw(
                &self.ctx.context,
                &rtv.expect("target view"),
                &srv,
                &srv,
                (SIZE, SIZE),
                &adjust(constants),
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

/// Signed distance as written in the shader, `p` relative to the shape centre.
fn sdf(p: [f32; 2], half: [f32; 2], radius: f32, power: f32) -> f32 {
    let q = [0, 1].map(|i| p[i].abs() - (half[i] - radius));
    let o = q.map(|v| v.max(0.0));
    let outside = if (power - 2.0).abs() < 0.05 {
        o[0].hypot(o[1])
    } else {
        (o[0].powf(power) + o[1].powf(power)).powf(power.recip())
    };
    outside + q[0].max(q[1]).min(0.0) - radius
}

fn coverage(d: f32) -> f32 {
    let t = ((d - 0.75) / -1.5).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The radius of `p`'s quadrant, at most the smaller half size.
fn quadrant(p: [f32; 2], half: [f32; 2], radii: [f32; 4]) -> f32 {
    let i = match (p[0] < 0.0, p[1] < 0.0) {
        (true, true) => 0,
        (false, true) => 1,
        (false, false) => 2,
        (true, false) => 3,
    };
    radii[i].min(half[0].min(half[1]))
}

/// Outward unit normal from differences 1 px apart, all with one radius.
fn normal(p: [f32; 2], half: [f32; 2], radius: f32, power: f32) -> [f32; 2] {
    let at = |x, y| sdf([x, y], half, radius, power);
    let g = [
        at(p[0] + 1.0, p[1]) - at(p[0] - 1.0, p[1]),
        at(p[0], p[1] + 1.0) - at(p[0], p[1] - 1.0),
    ];
    let len = g[0].hypot(g[1]).max(1e-4);
    g.map(|v| v / len)
}

/// Every pixel centre relative to the shape centre.
fn pixels() -> impl Iterator<Item = (u32, u32, [f32; 2])> {
    (0..SIZE).flat_map(|y| (0..SIZE).map(move |x| (x, y, [x as f32 + 0.5 - C, y as f32 + 0.5 - C])))
}

impl Image {
    fn rgba(&self, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * SIZE + x) * 4) as usize;
        let p = &self.0[i..i + 4];
        [p[2], p[1], p[0], p[3]]
    }
}

fn radii(values: [f32; 4]) -> impl Fn(GlassConstants) -> GlassConstants {
    move |c| {
        c.with_liquid(GpuLiquid {
            corner_radii: values,
            ..GpuLiquid::default()
        })
    }
}

fn lens_power(power: f32) -> impl Fn(GlassConstants) -> GlassConstants {
    move |c| {
        let mut liquid = GpuLiquid::default();
        liquid.params[2] = power;
        c.with_liquid(liquid)
    }
}

fn grey(_: u32, _: u32) -> [u8; 3] {
    [128; 3]
}

fn grey_x(x: u32, _: u32) -> [u8; 3] {
    [x as u8; 3]
}

fn grey_y(_: u32, y: u32) -> [u8; 3] {
    [y as u8; 3]
}

const RADII: [[f32; 4]; 6] = [
    [24.0, 24.0, 0.0, 24.0],
    [8.0, 32.0, 64.0, 0.0],
    [0.0; 4],
    [4096.0, 0.0, 4096.0, 0.0],
    [500.0; 4],
    [40.0, 0.0, 12.0, 30.0],
];

const HALVES: [[f32; 2]; 3] = [[100.0, 80.0], [110.0, 40.0], [40.0, 100.0]];

#[test]
fn layout_and_default() {
    assert_eq!(std::mem::size_of::<GlassConstants>(), 960);
    assert_eq!(std::mem::offset_of!(GlassConstants, liquid), 144);
    assert_eq!(std::mem::offset_of!(GlassConstants, lenses), 192);
    let rig = Rig::new();
    let lit = lens([150.0, 120.0], [50.0, 30.0], 30.0, [0.2, 0.4, 0.9, 0.6]);
    for power in [2.0, 4.5] {
        let s = Scene {
            power,
            shadow: 0.7,
            lens: Some(lit),
            ..scene()
        };
        let plain = rig.render(s, |c| {
            assert_eq!(c.liquid, GpuLiquid::default());
            c
        });
        assert!(rig.render(s, |c| c.with_liquid(GpuLiquid::default())) == plain);
        assert!(rig.render(s, radii([s.radius; 4])) == plain);
        assert!(rig.render(s, lens_power(2.0)) == plain);
    }
}

#[test]
fn pane_outline_follows_each_quadrant() {
    let rig = Rig::new();
    for half in HALVES {
        for power in [2.0, 4.5] {
            for values in RADII {
                let s = Scene {
                    look: neutral(),
                    half,
                    power,
                    ..scene()
                };
                let image = rig.render(s, radii(values));
                for (x, y, p) in pixels() {
                    let want = coverage(sdf(p, half, quadrant(p, half, values), power)) * 255.0;
                    let got = f32::from(image.rgba(x, y)[3]);
                    assert!(
                        (got - want).abs() <= 2.0,
                        "{values:?} {half:?} {power} at ({x},{y}): {got} want {want}"
                    );
                }
            }
        }
    }
}

#[test]
fn only_a_zero_radius_covers_its_corner_pixel() {
    let rig = Rig::new();
    let s = Scene {
        look: neutral(),
        ..scene()
    };
    for square in 0..4 {
        let mut values = [24.0; 4];
        values[square] = 0.0;
        let image = rig.render(s, radii(values));
        // Top left, top right, bottom right, bottom left.
        for (i, (x, y)) in [(28, 48), (227, 48), (227, 207), (28, 207)]
            .into_iter()
            .enumerate()
        {
            let a = image.rgba(x, y)[3];
            if i == square {
                assert!(a > 200, "square {square}: corner {i} has {a}");
            } else {
                assert_eq!(a, 0, "square {square}: corner {i}");
            }
        }
    }
}

/// Renders two ramps and compares the direction of every clear sample shift with `want`.
fn check_shifts(
    rig: &Rig,
    s: Scene,
    adjust: impl Fn(GlassConstants) -> GlassConstants,
    want: impl Fn([f32; 2]) -> Option<[f32; 2]>,
) -> [u32; 4] {
    let [gx, gy] = [grey_x as Paint, grey_y].map(|paint| rig.render(Scene { paint, ..s }, &adjust));
    let mut checked = [0; 4];
    for (x, y, p) in pixels() {
        let Some(n) = want(p) else { continue };
        let shift = [
            f32::from(gx.rgba(x, y)[0]) - x as f32,
            f32::from(gy.rgba(x, y)[0]) - y as f32,
        ];
        let len = shift[0].hypot(shift[1]);
        if len < 8.0 {
            continue;
        }
        let cos = (shift[0] * n[0] + shift[1] * n[1]) / len;
        assert!(cos > 0.985, "at ({x},{y}): {shift:?} against {n:?}");
        checked[usize::from(p[0] >= 0.0) + 2 * usize::from(p[1] >= 0.0)] += 1;
    }
    checked
}

#[test]
fn pane_bends_along_the_normal_of_its_quadrant() {
    let rig = Rig::new();
    for half in HALVES {
        for values in RADII {
            let s = Scene {
                look: bending(),
                half,
                ..scene()
            };
            let checked = check_shifts(&rig, s, radii(values), |p| {
                let r = quadrant(p, half, values);
                (sdf(p, half, r, 2.0) <= -0.8).then(|| normal(p, half, r, 2.0))
            });
            assert!(
                checked.iter().all(|&n| n > 100),
                "{values:?} {half:?}: {checked:?}"
            );
        }
    }
}

#[test]
fn shadow_takes_the_radius_from_its_own_centre() {
    let rig = Rig::new();
    let (opacity, offset) = (0.8, 30.0);
    for half in HALVES {
        for values in RADII {
            let s = Scene {
                look: neutral(),
                half,
                shadow: opacity,
                offset,
                ..scene()
            };
            let image = rig.render(s, radii(values));
            for (x, y, p) in pixels() {
                let a = coverage(sdf(p, half, quadrant(p, half, values), 2.0));
                let sp = [p[0], p[1] - offset];
                let t = sdf(sp, half, quadrant(sp, half, values), 2.0).max(0.0) / 12.0;
                let shadow = (-t * t * 2.5).exp() * opacity * (1.0 - a);
                let want = (a + shadow * (1.0 - a)) * 255.0;
                let got = f32::from(image.rgba(x, y)[3]);
                assert!(
                    (got - want).abs() <= 2.0,
                    "{values:?} {half:?} at ({x},{y}): {got} want {want}"
                );
            }
        }
    }
}

const LENS_HALF: [f32; 2] = [70.0, 45.0];

#[test]
fn lens_outline_is_a_squircle_of_the_given_power() {
    let rig = Rig::new();
    for radius in [0.0, 20.0, 45.0] {
        let s = Scene {
            paint: grey,
            look: neutral(),
            lens: Some(lens([C, C], LENS_HALF, radius, [1.0, 0.0, 0.0, 1.0])),
            ..scene()
        };
        for power in [2.0, 4.0, 8.0] {
            let image = rig.render(s, lens_power(power));
            let red = |x, y| {
                let [r, g, ..] = image.rgba(x, y);
                f32::from(r) - f32::from(g)
            };
            let full = red(128, 128);
            assert!(full > 40.0, "tint does not show: {full}");
            for (x, y, p) in pixels() {
                let want = coverage(sdf(p, LENS_HALF, radius, power)) * full;
                assert!(
                    (red(x, y) - want).abs() <= 3.0,
                    "radius {radius} power {power} at ({x},{y}): {} want {want}",
                    red(x, y)
                );
            }
        }
    }
}

#[test]
fn lens_bends_along_the_squircle_normal() {
    let rig = Rig::new();
    let s = Scene {
        look: bending(),
        lens: Some(lens([C, C], LENS_HALF, 40.0, [0.0; 4])),
        ..scene()
    };
    for power in [2.0, 4.0, 8.0] {
        let checked = check_shifts(&rig, s, lens_power(power), |p| {
            (sdf(p, LENS_HALF, 40.0, power) <= -0.8).then(|| normal(p, LENS_HALF, 40.0, power))
        });
        assert!(checked.iter().all(|&n| n > 100), "{power}: {checked:?}");
    }
}

#[test]
fn radii_and_lens_power_stay_apart() {
    let rig = Rig::new();
    let pane = Scene {
        shadow: 0.7,
        power: 4.5,
        ..scene()
    };
    for values in RADII {
        let want = rig.render(pane, radii(values));
        let both = rig.render(pane, |c| {
            let mut c = radii(values)(c);
            c.liquid.params[2] = 8.0;
            c
        });
        assert!(want == both, "lens power changed the pane: {values:?}");
    }
    let with_lens = Scene {
        paint: grey,
        look: neutral(),
        lens: Some(lens([C, C], LENS_HALF, 20.0, [1.0, 0.0, 0.0, 1.0])),
        ..scene()
    };
    let plain = rig.render(with_lens, |c| c);
    let cornered = rig.render(with_lens, radii([0.0, 60.0, 8.0, 40.0]));
    for (x, y, p) in pixels() {
        if sdf(p, LENS_HALF, 20.0, 2.0) <= 2.0 {
            assert_eq!(plain.rgba(x, y), cornered.rgba(x, y), "at ({x},{y})");
        }
    }
}

#[test]
fn off_centre_and_fractional_panes_follow_their_own_quadrants() {
    let rig = Rig::new();
    let mut cases = 0;
    for center in [[127.5, 128.5], [90.25, 150.75], [170.0, 95.5]] {
        for half in [[60.5, 45.5], [33.0, 70.5]] {
            for values in RADII {
                for (power, offset) in [(2.0, -30.0), (4.5, 0.0), (2.0, 17.5)] {
                    let s = Scene {
                        look: neutral(),
                        center,
                        half,
                        power,
                        shadow: 0.8,
                        offset,
                        ..scene()
                    };
                    let image = rig.render(s, radii(values));
                    for (x, y, _) in pixels() {
                        let p = [x as f32 + 0.5 - center[0], y as f32 + 0.5 - center[1]];
                        let a = coverage(sdf(p, half, quadrant(p, half, values), power));
                        let sp = [p[0], p[1] - offset];
                        let sd = sdf(sp, half, quadrant(sp, half, values), power);
                        let t = sd.max(0.0) / 12.0;
                        let shadow = (-t * t * 2.5).exp() * 0.8 * (1.0 - a);
                        let want = (a + shadow * (1.0 - a)) * 255.0;
                        let got = f32::from(image.rgba(x, y)[3]);
                        assert!(
                            (got - want).abs() <= 2.0,
                            "{center:?} {half:?} {values:?} {power} {offset} at ({x},{y}): \
                             {got} want {want}"
                        );
                    }
                    cases += 1;
                }
            }
        }
    }
    assert_eq!(cases, 3 * 2 * RADII.len() * 3);
}

/// Next to an axis, a sample 1 px away lies in the neighbouring quadrant.
#[test]
fn axis_pixels_keep_the_centre_quadrant_for_all_samples() {
    let rig = Rig::new();
    // Strong bending: every covered pixel down to 45 px deep shifts by the full 24 px.
    let look = ResolvedLook {
        refraction: 10.0,
        ..neutral()
    };
    for half in [[40.0, 100.0], [100.0, 40.0], [40.0, 40.0]] {
        for bits in 0..16 {
            let values: [f32; 4] =
                std::array::from_fn(|i| if bits & (1 << i) == 0 { 0.0 } else { 40.0 });
            let s = Scene {
                look,
                half,
                bevel: 80.0,
                ..scene()
            };
            let [gx, gy] = [grey_x as Paint, grey_y]
                .map(|paint| rig.render(Scene { paint, ..s }, radii(values)));
            let mut checked = 0;
            for (x, y, p) in pixels() {
                let r = quadrant(p, half, values);
                let d = sdf(p, half, r, 2.0);
                if p[0].abs().min(p[1].abs()) > 1.0 || !(-45.0..=-0.8).contains(&d) {
                    continue;
                }
                let n = normal(p, half, r, 2.0);
                let got = [
                    f32::from(gx.rgba(x, y)[0]) - x as f32,
                    f32::from(gy.rgba(x, y)[0]) - y as f32,
                ];
                assert!(
                    (got[0] - 24.0 * n[0]).hypot(got[1] - 24.0 * n[1]) <= 1.5,
                    "{half:?} {values:?} at ({x},{y}): {got:?} against {n:?}"
                );
                checked += 1;
            }
            assert!(checked >= 100, "{half:?} {values:?}: {checked}");
        }
    }
}

#[test]
fn raw_values_render_as_their_bounded_ones() {
    let rig = Rig::new();
    let s = Scene {
        look: bending(),
        lens: Some(lens(
            [150.0, 120.0],
            [50.0, 30.0],
            30.0,
            [0.2, 0.4, 0.9, 0.6],
        )),
        ..scene()
    };
    let raw = |params: LiquidParams| rig.render(s, move |c| c.with_liquid(params.to_gpu(0)));
    for (value, bounded) in [
        (f32::NAN, 0.0),
        (f32::INFINITY, 0.0),
        (f32::NEG_INFINITY, 0.0),
        (-5.0, 0.0),
        (-0.0, 0.0),
        (1e9, 80.0),
    ] {
        for slot in 0..4 {
            let mut given = [24.0; 4];
            given[slot] = value;
            let mut want = [24.0; 4];
            want[slot] = bounded;
            let image = raw(LiquidParams {
                corner_radii: Some(given),
                ..LiquidParams::default()
            });
            assert!(
                image == rig.render(s, radii(want)),
                "radius {value} in {slot}"
            );
        }
    }
    for (value, bounded) in [
        (f32::NAN, 2.0),
        (f32::INFINITY, 2.0),
        (f32::NEG_INFINITY, 2.0),
        (-3.0, 2.0),
        (0.0, 2.0),
        (2.04, 2.0),
        (100.0, 8.0),
    ] {
        let image = raw(LiquidParams {
            lens_corner_power: value,
            ..LiquidParams::default()
        });
        assert!(image == rig.render(s, lens_power(bounded)), "power {value}");
    }
}

#[test]
fn every_packed_lens_takes_the_power() {
    let rig = Rig::new();
    let half = [18.0, 14.0];
    let centers: [[f32; 2]; MAX_LENSES] =
        std::array::from_fn(|i| [56.0 + 48.0 * (i % 4) as f32, 56.0 + 48.0 * (i / 4) as f32]);
    let s = Scene {
        paint: grey,
        look: neutral(),
        half: [110.0, 110.0],
        ..scene()
    };
    let image = rig.render(s, |c| {
        let mut c = lens_power(8.0)(c);
        c.lenses = centers.map(|at| lens(at, half, 14.0, [1.0, 0.0, 0.0, 1.0]));
        c.shadow_params[3] = MAX_LENSES as f32;
        c
    });
    let red = |x, y| {
        let [r, g, ..] = image.rgba(x, y);
        f32::from(r) - f32::from(g)
    };
    let full = red(56, 56);
    assert!(full > 40.0, "tint does not show: {full}");
    for (i, at) in centers.into_iter().enumerate() {
        let (cx, cy) = (at[0] as u32, at[1] as u32);
        for y in cy - 20..cy + 20 {
            for x in cx - 22..cx + 22 {
                let p = [x as f32 + 0.5 - at[0], y as f32 + 0.5 - at[1]];
                let want = coverage(sdf(p, half, 14.0, 8.0)) * full;
                assert!(
                    (red(x, y) - want).abs() <= 3.0,
                    "lens {i} at ({x},{y}): {} want {want}",
                    red(x, y)
                );
            }
        }
    }
}
