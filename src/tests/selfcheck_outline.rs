//! GPU readback checks for the solid outline along the pane's edge.

use super::*;
use crate::contrast::wcag_contrast_ratio;
use crate::d3d::D3dContext;
use crate::liquid::LiquidParams;
use crate::look::{GlassPreset, LookParams};
use crate::shape::{CornerStyle, GlassShape};
use crate::types::TextureRegion;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE, D3D11_SUBRESOURCE_DATA,
    D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT, ID3D11Texture2D,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};

const SIZE: u32 = 128;
const RGB: [f32; 3] = [0.2, 0.4, 0.8];
const BGRA: [u8; 4] = [204, 102, 51, 255];

#[derive(Clone, Copy, Debug)]
struct Scene {
    shape: ResolvedShape,
    radii: Option<[f32; 4]>,
    preset: GlassPreset,
    presence: f32,
    /// One colour for the backdrop and the tint, without lens, cursor and shadow.
    solid: Option<u8>,
}

fn shape(width: f32, height: f32, radius: f32, power: f32) -> ResolvedShape {
    GlassShape::RoundedRect {
        x: 64.0 - width / 2.0,
        y: 64.0 - height / 2.0,
        width,
        height,
        corner_radius_px: radius,
        corner_style: CornerStyle::Squircle(power),
    }
    .resolve(SIZE, SIZE)
}

fn scene(shape: ResolvedShape) -> Scene {
    Scene {
        shape,
        radii: None,
        preset: GlassPreset::Frosted,
        presence: 1.0,
        solid: None,
    }
}

fn shapes() -> Vec<Scene> {
    let per_corner = Some([0.0, 8.0, 24.0, 48.0]);
    let mut all: Vec<Scene> = [
        shape(96.0, 96.0, 12.0, 2.0),
        shape(96.0, 96.0, 24.0, 4.5),
        shape(96.0, 96.0, 48.0, 8.0),
        shape(100.0, 70.0, 30.0, 8.0),
        shape(96.0, 96.0, 0.0, 4.5),
        GlassShape::Capsule {
            x: 16.0,
            y: 40.0,
            width: 96.0,
            height: 48.0,
        }
        .resolve(SIZE, SIZE),
    ]
    .map(scene)
    .to_vec();
    all.push(Scene {
        radii: per_corner,
        ..scene(shape(96.0, 96.0, 12.0, 4.5))
    });
    all
}

fn texture(ctx: &D3dContext, data: Option<&[u8]>) -> ID3D11Texture2D {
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
        BindFlags: if data.is_some() {
            D3D11_BIND_SHADER_RESOURCE.0 as u32
        } else {
            D3D11_BIND_RENDER_TARGET.0 as u32
        },
        CPUAccessFlags: 0,
        MiscFlags: 0,
    };
    let init = data.map(|d| D3D11_SUBRESOURCE_DATA {
        pSysMem: d.as_ptr().cast(),
        SysMemPitch: SIZE * 4,
        SysMemSlicePitch: 0,
    });
    let mut tex = None;
    // SAFETY: `data`, when given, holds SIZE x SIZE BGRA texels.
    unsafe {
        ctx.device
            .CreateTexture2D(&desc, init.as_ref().map(std::ptr::from_ref), Some(&mut tex))
    }
    .expect("texture");
    tex.expect("texture")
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

    fn outlined(&mut self, s: Scene, rgb: [f32; 3], width: f32) -> Vec<u8> {
        self.pipeline.set_outline(GlassOutline::new(rgb, width));
        self.draw(s)
    }

    fn plain(&mut self, s: Scene) -> Vec<u8> {
        self.pipeline.set_outline(GlassOutline::default());
        self.draw(s)
    }

    fn draw(&self, s: Scene) -> Vec<u8> {
        let pixels: Vec<u8> = (0..SIZE * SIZE)
            .flat_map(|i| {
                let (x, y) = (i % SIZE, i / SIZE);
                s.solid.map_or_else(
                    || [(x * 8 % 256) as u8, (y * 8 % 256) as u8, (x + y) as u8, 255],
                    |v| [v, v, v, 255],
                )
            })
            .collect();
        let src = texture(&self.ctx, Some(&pixels));
        let dst = texture(&self.ctx, None);
        let (mut srv, mut rtv) = (None, None);
        // SAFETY: each texture has the flag its view needs.
        unsafe {
            self.ctx
                .device
                .CreateShaderResourceView(&src, None, Some(&mut srv))
                .expect("view");
            self.ctx
                .device
                .CreateRenderTargetView(&dst, None, Some(&mut rtv))
                .expect("target view");
        }
        let srv = srv.expect("view");

        let params = LookParams::from_preset(s.preset);
        let mut look = params.resolve(0.5);
        let mut lenses = [GpuLens::default(); MAX_LENSES];
        let busy = s.solid.is_none();
        if let Some(v) = s.solid {
            look.tint_rgb = [f32::from(v) / 255.0; 3];
        } else {
            // A lens and the cursor light on the top edge.
            lenses[0] = GpuLens {
                rect: [64.0, 18.0, 16.0, 10.0],
                params: [10.0, 1.0, 1.1, 1.0],
                tint: [1.0, 0.2, 0.1, 0.3],
            };
        }
        let constants = GlassConstants::build(
            (SIZE, SIZE),
            [0.0, 0.0, 1.0, 1.0],
            s.shape,
            DropShadow {
                opacity: if busy { 0.5 } else { 0.0 },
                blur_px: 12.0,
                offset_y_px: 6.0,
            },
            look,
            lenses,
            u32::from(busy),
            busy.then_some([60.0, 18.0]),
            1.0,
            0.0,
        )
        .with_surface(params.surface.to_gpu())
        .with_liquid(
            LiquidParams {
                corner_radii: s.radii,
                presence: s.presence,
                ..LiquidParams::default()
            }
            .to_gpu(0),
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
            .expect("readback")
    }
}

fn at(img: &[u8], x: u32, y: u32) -> [u8; 4] {
    let i = ((y * SIZE + x) * 4) as usize;
    img[i..i + 4].try_into().expect("pixel")
}

fn close(a: [u8; 4], b: [u8; 4], limit: u8) -> bool {
    a.iter().zip(b).all(|(&a, b)| a.abs_diff(b) <= limit)
}

/// The distance of every pixel centre to the pane's edge, positive inside,
/// measured to a fine polygon of the outline.
fn distances(s: Scene) -> Vec<f32> {
    let [hw, hh] = s.shape.half_size;
    let p = s.shape.squircle_power;
    let radii = s.radii.unwrap_or([s.shape.corner_radius; 4]);
    let mut edge = Vec::new();
    // Bottom right, bottom left, top left, top right; y points down.
    for (quarter, r) in [radii[2], radii[3], radii[0], radii[1]]
        .into_iter()
        .enumerate()
    {
        let r = r.min(hw.min(hh));
        let sx = if quarter == 1 || quarter == 2 {
            -1.0
        } else {
            1.0
        };
        let sy = if quarter >= 2 { -1.0 } else { 1.0 };
        // Steps of 3 degrees: at 48 px the chords are 0.02 px off the curve.
        for i in 0..=30 {
            let step = if quarter % 2 == 0 { i } else { 30 - i };
            let (sin, cos) = (step as f32 * 3.0).to_radians().sin_cos();
            let (sin, cos) = (sin.max(0.0), cos.max(0.0));
            let k = r / (cos.powf(p) + sin.powf(p)).powf(1.0 / p);
            edge.push([sx * (hw - r + k * cos), sy * (hh - r + k * sin)]);
        }
    }
    (0..SIZE * SIZE)
        .map(|i| {
            let q = [
                (i % SIZE) as f32 + 0.5 - s.shape.center[0],
                (i / SIZE) as f32 + 0.5 - s.shape.center[1],
            ];
            let mut best = f32::MAX;
            let mut inside = true;
            for (j, &a) in edge.iter().enumerate() {
                let b = edge[(j + 1) % edge.len()];
                let (e, w) = ([b[0] - a[0], b[1] - a[1]], [q[0] - a[0], q[1] - a[1]]);
                let len = e[0] * e[0] + e[1] * e[1];
                if len == 0.0 {
                    continue;
                }
                let t = ((w[0] * e[0] + w[1] * e[1]) / len).clamp(0.0, 1.0);
                best = best.min((w[0] - t * e[0]).hypot(w[1] - t * e[1]));
                inside &= e[0] * w[1] - e[1] * w[0] >= 0.0;
            }
            if inside { best } else { -best }
        })
        .collect()
}

/// Whether the pane covers the pixel fully. The pane's own antialiasing measures
/// a squircle corner in its own norm, so it may reach a little further in.
fn covered(d: f32, plain: [u8; 4]) -> bool {
    assert!(d < 1.5 || plain[3] == 255, "edge too wide at distance {d}");
    d >= 0.75 && plain[3] == 255
}

#[test]
fn no_width_changes_no_byte() {
    let mut rig = Rig::new();
    // The shader without the outline block.
    let from = VITRUM_GLASS_PS_HLSL
        .find("        // High-contrast outline")
        .expect("outline block");
    let to = VITRUM_GLASS_PS_HLSL
        .find("        // Premultiplied alpha compositing")
        .expect("compositing");
    let without = [&VITRUM_GLASS_PS_HLSL[..from], &VITRUM_GLASS_PS_HLSL[to..]].concat();
    let mut old = Rig::new();
    old.pipeline.ps =
        create_pixel_shader(&old.ctx.device, &without, "ps_glass").expect("old shader");

    for &preset in GlassPreset::ALL.iter() {
        for base in shapes() {
            let s = Scene { preset, ..base };
            let want = old.draw(s);
            assert!(rig.draw(s) == want, "never set: {s:?}");
            assert!(rig.outlined(s, RGB, 3.0) != want, "no outline: {s:?}");
            assert!(rig.plain(s) == want, "after an outline: {s:?}");
            assert!(rig.outlined(s, RGB, 0.0) == want, "width 0: {s:?}");
        }
    }
}

#[test]
fn straight_edges_have_the_width_in_solid_colour() {
    let mut rig = Rig::new();
    for &preset in GlassPreset::ALL.iter() {
        let s = Scene {
            preset,
            ..scene(shape(96.0, 96.0, 12.0, 4.5))
        };
        let plain = rig.plain(s);
        for width in [1u32, 2, 3] {
            let img = rig.outlined(s, RGB, width as f32);
            // Rows and columns from 16 to 111 are the pane; 40..88 is straight.
            for along in 40..88 {
                for inwards in 0..=width {
                    let (near, far) = (16 + inwards, 111 - inwards);
                    for (x, y) in [(along, near), (along, far), (near, along), (far, along)] {
                        let got = at(&img, x, y);
                        let what = format!("{preset:?} width {width} ({x},{y}) {got:?}");
                        if inwards == width {
                            assert_eq!(got, at(&plain, x, y), "inside changed: {what}");
                        } else if inwards > 0 {
                            assert_eq!(got, BGRA, "{what}");
                        } else {
                            // The edge pixel keeps the pane's antialiasing.
                            assert_eq!(got[3], at(&plain, x, y)[3], "{what}");
                            let a = f32::from(got[3]) / 255.0;
                            // The shadow shares the alpha outside the colour.
                            let full = BGRA.map(|v| (f32::from(v) * a) as u8);
                            assert!(got[0].abs_diff(full[0]) <= 10 && got[0] > got[1], "{what}");
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn width_is_the_same_all_the_way_round() {
    let mut rig = Rig::new();
    for s in shapes() {
        let distance = distances(s);
        let plain = rig.plain(s);
        for width in [1.0f32, 2.0, 3.0, 6.0] {
            let img = rig.outlined(s, RGB, width);
            for (i, &d) in distance.iter().enumerate() {
                let (x, y) = (i as u32 % SIZE, i as u32 / SIZE);
                let (got, old) = (at(&img, x, y), at(&plain, x, y));
                let what = format!("{s:?} width {width} ({x},{y}) distance {d}: {got:?}");
                assert_eq!(got[3], old[3], "alpha: {what}");
                if d >= width + 1.0 {
                    assert_eq!(got, old, "too wide: {what}");
                } else if d <= width - 1.0 && covered(d, old) {
                    assert_eq!(got, BGRA, "too narrow: {what}");
                }
            }
        }
    }
}

#[test]
fn presence_fades_the_outline() {
    let mut rig = Rig::new();
    let mut s = scene(shape(96.0, 96.0, 12.0, 4.5));
    s.presence = 0.0;
    assert!(rig.outlined(s, RGB, 3.0).iter().all(|&v| v == 0));
    s.presence = 0.5;
    let plain = rig.plain(s);
    let img = rig.outlined(s, RGB, 3.0);
    for x in 40..88 {
        for y in [17, 18, 109, 110] {
            let old = at(&plain, x, y);
            let half = std::array::from_fn(|c| old[c].midpoint(BGRA[c]));
            assert!(close(at(&img, x, y), half, 2), "({x},{y})");
        }
        assert_eq!(at(&img, x, 64), at(&plain, x, 64));
    }
}

#[test]
fn hostile_values_give_none_or_a_full_pane() {
    let mut rig = Rig::new();
    let mut all = shapes();
    all.push(scene(shape(96.0, 40.0, 20.0, 8.0)));
    all.push(scene(shape(97.0, 41.0, 6.0, 2.0)));
    for s in all {
        let plain = rig.plain(s);
        for width in [f32::NAN, -1.0, -f32::MAX, f32::NEG_INFINITY] {
            assert!(rig.outlined(s, RGB, width) == plain, "{s:?} width {width}");
        }
        let distance = distances(s);
        let half = s.shape.half_size[0].min(s.shape.half_size[1]);
        for width in [half + 0.5, 200.0, 1e9, f32::MAX, f32::INFINITY] {
            let img = rig.outlined(s, RGB, width);
            for (i, &d) in distance.iter().enumerate() {
                if covered(d, at(&plain, i as u32 % SIZE, i as u32 / SIZE)) {
                    let got = &img[i * 4..i * 4 + 4];
                    assert_eq!(got, BGRA, "{s:?} width {width} pixel {i}");
                }
            }
        }
    }
    let s = scene(shape(96.0, 96.0, 12.0, 4.5));
    let img = rig.outlined(s, [f32::NAN, 7.0, -3.0], 3.0);
    assert_eq!(at(&img, 64, 17), [0, 255, 0, 255]);
    let img = rig.outlined(s, [f32::INFINITY, f32::NEG_INFINITY, f32::NAN], 3.0);
    assert_eq!(at(&img, 64, 17), [0, 0, 255, 255]);
}

#[test]
fn outline_stands_out_from_a_solid_fill() {
    let mut rig = Rig::new();
    let rgb = |p: [u8; 4]| [p[2], p[1], p[0]].map(|v| f32::from(v) / 255.0);
    for &preset in GlassPreset::ALL.iter() {
        for (fill, outline) in [(0u8, 1.0f32), (255, 0.0)] {
            let s = Scene {
                preset,
                solid: Some(fill),
                ..scene(shape(96.0, 96.0, 12.0, 4.5))
            };
            let img = rig.outlined(s, [outline; 3], 2.0);
            let ratio = wcag_contrast_ratio(rgb(at(&img, 64, 17)), rgb(at(&img, 64, 64)));
            assert!(ratio >= 7.0, "{preset:?} fill {fill}: {ratio}");
        }
    }
}

// Attack on the unit's own claims.

/// Checks "the width is the same all the way round, within 1 px" against the
/// distance to the outline's polygon.
fn assert_width(rig: &mut Rig, s: Scene, widths: &[f32]) {
    let distance = distances(s);
    let plain = rig.plain(s);
    for &width in widths {
        let img = rig.outlined(s, RGB, width);
        for (i, &d) in distance.iter().enumerate() {
            let (x, y) = (i as u32 % SIZE, i as u32 / SIZE);
            let (got, old) = (at(&img, x, y), at(&plain, x, y));
            let what = format!("{s:?} width {width} ({x},{y}) distance {d}: {got:?}");
            assert_eq!(got[3], old[3], "alpha: {what}");
            if d >= width + 1.0 {
                assert_eq!(got, old, "too wide: {what}");
            } else if d <= width - 1.0 && covered(d, old) {
                assert_eq!(got, BGRA, "too narrow: {what}");
            }
        }
    }
}

#[test]
fn attack_width_over_powers_radii_and_wide_outlines() {
    let mut rig = Rig::new();
    let mut cases = 0;
    for power in [2.0, 2.04, 2.1, 3.0, 4.5, 8.0] {
        // The values beside 4.5 put a pixel centre a hair past where a corner starts.
        for radius in [
            0.0,
            3.0,
            4.500_000_5,
            4.500_001,
            4.500_01,
            4.501,
            8.0,
            12.0,
            24.0,
            48.0,
        ] {
            for (width, height) in [(96.0, 96.0), (100.0, 71.0)] {
                let mut s = scene(shape(width, height, radius, power));
                s.preset = GlassPreset::Crystal;
                assert_width(&mut rig, s, &[1.0, 2.0, 2.5, 3.0, 4.5, 8.0, 10.0, 13.0]);
                cases += 1;
            }
        }
    }
    assert_eq!(cases, 120);
}

#[test]
fn attack_a_set_outline_stays_and_its_values_are_bounded() {
    let mut rig = Rig::new();
    let s = scene(shape(96.0, 96.0, 12.0, 4.5));
    let first = rig.outlined(s, RGB, 3.0);
    assert!(rig.draw(s) == first && rig.draw(s) == first);

    let hostile = [
        f32::NAN,
        f32::NEG_INFINITY,
        -1.0,
        -0.0,
        0.5,
        2.0,
        f32::INFINITY,
    ];
    for v in hostile {
        let want = if v.is_nan() { 0.0 } else { v.max(0.0) };
        let [r, g, b, w] = GlassOutline::new([v; 3], v).rgbw;
        assert_eq!([r, g, b], [want.min(1.0); 3], "colour {v}");
        assert_eq!(w, want.min(65536.0), "width {v}");
    }
    assert_eq!(GlassOutline::default().rgbw, [0.0; 4]);
    assert_eq!(size_of::<GlassOutline>(), 16);
}
