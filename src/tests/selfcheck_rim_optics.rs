//! GPU readback checks for the refracting rim: displacement, sampling bounds and rim clarity.

use super::*;
use crate::blur::BlurPyramid;
use crate::d3d::D3dContext;
use crate::look::{GlassPreset, LookParams};
use crate::types::TextureRegion;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE, D3D11_SUBRESOURCE_DATA,
    D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT, ID3D11Texture2D,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};

const RED: [u8; 3] = [255, 0, 0];
const GREEN: [u8; 3] = [0, 255, 0];

/// One render: a capture painted by `paint` (RGB) seen through a window.
struct Scene {
    capture: [u32; 2],
    window: [u32; 2],
    uv: [f32; 4],
    shape: ResolvedShape,
    shadow_opacity: f32,
    look: ResolvedLook,
    lens: Option<GpuLens>,
}

impl Scene {
    fn new(capture: u32, window: u32, shape: ResolvedShape, look: ResolvedLook) -> Self {
        let size = window as f32 / capture as f32;
        let at = (1.0 - size) / 2.0;
        Self {
            capture: [capture; 2],
            window: [window; 2],
            uv: [at, at, size, size],
            shape,
            shadow_opacity: 0.0,
            look,
            lens: None,
        }
    }

    /// A rectangular window whose top-left corner sits at `origin` in a rectangular capture.
    fn placed(mut self, capture: [u32; 2], window: [u32; 2], origin: [u32; 2]) -> Self {
        self.capture = capture;
        self.window = window;
        self.uv = [
            origin[0] as f32 / capture[0] as f32,
            origin[1] as f32 / capture[1] as f32,
            window[0] as f32 / capture[0] as f32,
            window[1] as f32 / capture[1] as f32,
        ];
        self
    }

    fn render(&self, paint: impl Fn(u32, u32) -> [u8; 3]) -> Image {
        let ctx = D3dContext::new().expect("D3D11 device");
        let mut pixels = Vec::new();
        let [cw, ch] = self.capture;
        let [ww, wh] = self.window;
        for y in 0..ch {
            for x in 0..cw {
                let [r, g, b] = paint(x, y);
                pixels.extend_from_slice(&[b, g, r, 255]);
            }
        }
        let (_src, src_srv) = source_texture(&ctx, self.capture, &pixels);
        let dst = target_texture(&ctx, self.window);
        let mut rtv = None;
        // SAFETY: `dst` has the render-target bind flag.
        unsafe {
            ctx.device
                .CreateRenderTargetView(&dst, None, Some(&mut rtv))
        }
        .expect("rtv");

        let mut pyramid = BlurPyramid::new(&ctx.device).expect("blur");
        let blur_srv = if self.look.blur_passes == 0 {
            src_srv.clone()
        } else {
            pyramid
                .run(
                    &ctx.device,
                    &ctx.context,
                    &src_srv,
                    (cw, ch),
                    self.uv,
                    (ww, wh),
                    self.look.blur_passes,
                    self.look.blur_offset,
                )
                .expect("blur run")
                .0
                .clone()
        };

        let mut lenses = [GpuLens::default(); MAX_LENSES];
        if let Some(lens) = self.lens {
            lenses[0] = lens;
        }
        let constants = GlassConstants::build(
            (ww, wh),
            self.uv,
            self.shape,
            DropShadow {
                opacity: self.shadow_opacity,
                blur_px: 12.0,
                offset_y_px: 4.0,
            },
            self.look,
            lenses,
            u32::from(self.lens.is_some()),
            None,
            0.0,
            0.0,
        );
        GlassPipeline::new(&ctx.device)
            .expect("pipeline")
            .draw(
                &ctx.context,
                &rtv.expect("rtv"),
                &src_srv,
                &blur_srv,
                (ww, wh),
                &constants,
            )
            .expect("draw");
        let bgra = ctx
            .readback_region_bgra(
                &dst,
                TextureRegion {
                    x: 0,
                    y: 0,
                    width: ww,
                    height: wh,
                },
            )
            .expect("readback");
        Image { width: ww, bgra }
    }
}

struct Image {
    width: u32,
    bgra: Vec<u8>,
}

impl Image {
    fn rgba(&self, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * self.width + x) * 4) as usize;
        let p = &self.bgra[i..i + 4];
        [p[2], p[1], p[0], p[3]]
    }
}

fn texture_desc([width, height]: [u32; 2], bind: u32) -> D3D11_TEXTURE2D_DESC {
    D3D11_TEXTURE2D_DESC {
        Width: width,
        Height: height,
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Usage: D3D11_USAGE_DEFAULT,
        BindFlags: bind,
        CPUAccessFlags: 0,
        MiscFlags: 0,
    }
}

fn source_texture(
    ctx: &D3dContext,
    size: [u32; 2],
    pixels: &[u8],
) -> (ID3D11Texture2D, ID3D11ShaderResourceView) {
    let desc = texture_desc(size, D3D11_BIND_SHADER_RESOURCE.0 as u32);
    let init = D3D11_SUBRESOURCE_DATA {
        pSysMem: pixels.as_ptr().cast(),
        SysMemPitch: size[0] * 4,
        SysMemSlicePitch: 0,
    };
    let mut tex = None;
    // SAFETY: `pixels` holds `width * height` BGRA texels, as `desc` and `init` describe.
    unsafe {
        ctx.device
            .CreateTexture2D(&desc, Some(&init), Some(&mut tex))
    }
    .expect("source texture");
    let tex = tex.expect("source texture");
    let mut srv = None;
    // SAFETY: `tex` has the shader-resource bind flag.
    unsafe {
        ctx.device
            .CreateShaderResourceView(&tex, None, Some(&mut srv))
    }
    .expect("source view");
    (tex, srv.expect("source view"))
}

fn target_texture(ctx: &D3dContext, size: [u32; 2]) -> ID3D11Texture2D {
    let desc = texture_desc(size, D3D11_BIND_RENDER_TARGET.0 as u32);
    let mut tex = None;
    // SAFETY: valid render-target descriptor without initial data.
    unsafe { ctx.device.CreateTexture2D(&desc, None, Some(&mut tex)) }.expect("target texture");
    tex.expect("target texture")
}

/// A centred rounded rect with circular corners.
fn shape(window: u32, half: f32, corner_radius: f32, bevel_width: f32) -> ResolvedShape {
    let c = window as f32 / 2.0;
    ResolvedShape {
        center: [c, c],
        half_size: [half, half],
        corner_radius,
        squircle_power: 2.0,
        bevel_width,
    }
}

/// No tint, highlights, grain or saturation change: the output is the sampled backdrop.
fn neutral(frost: f32, refraction: f32, dispersion: f32) -> ResolvedLook {
    ResolvedLook {
        frost,
        tint_rgb: [0.0; 3],
        tint_alpha: 0.0,
        refraction,
        dispersion,
        saturation: 1.0,
        rim_light: 0.0,
        grain: 0.0,
        light_weight: 0.0,
        blur_passes: if frost > 0.01 { 4 } else { 0 },
        blur_offset: 0.5 + frost * 2.0,
    }
}

fn edge_t(d: f32, bevel: f32) -> f32 {
    (1.0 + d / bevel).clamp(0.0, 1.0)
}

/// The displacement of the written spec, in pixels, before dispersion.
fn spec_shift(edge: f32, refraction: f32, bevel: f32) -> f32 {
    let x = edge.min(0.999);
    let slope = x.powi(3) / (1.0 - x.powi(4)).powf(0.75);
    let cos1 = 1.0 / (1.0 + slope * slope).sqrt();
    let sin1 = slope * cos1;
    let sin2 = sin1 / 1.5;
    let cos2 = (1.0 - sin2 * sin2).sqrt();
    let raw = (sin1 * cos2 - cos1 * sin2) / (cos1 * cos2 + sin1 * sin2);
    let s = (edge / 0.25).clamp(0.0, 1.0);
    let bend = raw / 1.25_f32.sqrt() * s * s * (3.0 - 2.0 * s);
    (bend * refraction * bevel * 1.4).min(24.0)
}

/// Per-channel displacement `[r, g, b]` of the written spec.
fn spec_channels(edge: f32, refraction: f32, dispersion: f32, bevel: f32) -> [f32; 3] {
    let shift = spec_shift(edge, refraction, bevel);
    let disp = if dispersion <= 0.01 || edge <= 0.01 {
        0.0
    } else {
        dispersion * 0.10 * edge * edge
    };
    [
        shift * (1.0 - disp),
        shift,
        (shift * (1.0 + disp)).min(24.0),
    ]
}

fn sdf(p: [f32; 2], half: [f32; 2], radius: f32) -> f32 {
    let q = [
        p[0].abs() - (half[0] - radius),
        p[1].abs() - (half[1] - radius),
    ];
    q[0].max(0.0).hypot(q[1].max(0.0)) + q[0].max(q[1]).min(0.0) - radius
}

fn normal(p: [f32; 2], half: [f32; 2], radius: f32) -> [f32; 2] {
    let gx = sdf([p[0] + 1.0, p[1]], half, radius) - sdf([p[0] - 1.0, p[1]], half, radius);
    let gy = sdf([p[0], p[1] + 1.0], half, radius) - sdf([p[0], p[1] - 1.0], half, radius);
    let len = gx.hypot(gy).max(1e-4);
    [gx / len, gy / len]
}

/// A linear ramp: the value read back is the sampled position minus half a texel.
fn grey_x(x: u32, _: u32) -> [u8; 3] {
    [x as u8; 3]
}

fn grey_y(_: u32, y: u32) -> [u8; 3] {
    [y as u8; 3]
}

#[test]
fn displacement_matches_the_spec_on_every_pixel() {
    let (half, radius) = (80.0, 30.0);
    for (refraction, dispersion, bevel) in [
        (0.0, 0.0, 14.0),
        (0.0, 1.0, 14.0),
        (0.5, 0.0, 14.0),
        (1.0, 0.0, 6.0),
        (1.0, 1.0, 14.0),
        // Far beyond any real bevel, so the 24 px cap decides.
        (1.0, 1.0, 40.0),
    ] {
        let look = neutral(0.0, refraction, dispersion);
        let scene = Scene::new(256, 256, shape(256, half, radius, bevel), look);
        for (axis, paint) in [grey_x as fn(u32, u32) -> [u8; 3], grey_y]
            .iter()
            .enumerate()
        {
            let image = scene.render(paint);
            for y in 0..256 {
                for x in 0..256 {
                    let at = [x as f32 + 0.5, y as f32 + 0.5];
                    let p = [at[0] - 128.0, at[1] - 128.0];
                    let d = sdf(p, [half; 2], radius);
                    if d > -0.8 {
                        continue;
                    }
                    let n = normal(p, [half; 2], radius);
                    let shifts = spec_channels(edge_t(d, bevel), refraction, dispersion, bevel);
                    let got = image.rgba(x, y);
                    for (c, shift) in shifts.iter().enumerate() {
                        let want = at[axis] + n[axis] * shift - 0.5;
                        assert!(
                            (f32::from(got[c]) - want).abs() <= 1.0,
                            "r={refraction} disp={dispersion} bevel={bevel} axis={axis} \
                             channel={c} at ({x},{y}): got {} want {want}",
                            got[c]
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn lens_displacement_matches_the_spec_and_is_capped_on_every_side() {
    let (half, radius) = ([60.0_f32, 40.0], 40.0);
    // (look refraction, lens boost, look dispersion)
    for (refraction, boost, dispersion) in [
        (1.0, 1.0, 1.0),
        (1.0, 0.0, 1.0),
        (0.3, 0.5, 0.0),
        (0.2, 5.0, 0.4),
        (0.6, 1.25, 0.2),
    ] {
        let look = neutral(0.0, refraction, dispersion);
        let mut scene = Scene::new(256, 256, shape(256, 100.0, 30.0, 14.0), look);
        scene.lens = Some(GpuLens {
            rect: [128.0, 128.0, half[0], half[1]],
            params: [radius, 1.0, boost, 0.0],
            tint: [0.0; 4],
        });
        let strength = (refraction * boost).min(1.0);
        let dispersion = (dispersion * 1.25_f32).min(1.0);
        for (axis, paint) in [grey_x as fn(u32, u32) -> [u8; 3], grey_y]
            .iter()
            .enumerate()
        {
            let image = scene.render(paint);
            let mut checked = 0;
            for y in 88..168 {
                for x in 68..188 {
                    let at = [x as f32 + 0.5, y as f32 + 0.5];
                    let p = [at[0] - 128.0, at[1] - 128.0];
                    let d = sdf(p, half, radius);
                    if d > -0.8 {
                        continue;
                    }
                    checked += 1;
                    let n = normal(p, half, radius);
                    // The lens bevel is min(min(half) * 0.72, 24).
                    let shifts = spec_channels(edge_t(d, 24.0), strength, dispersion, 24.0);
                    let got = image.rgba(x, y);
                    for (c, shift) in shifts.iter().enumerate() {
                        assert!(*shift <= 24.0);
                        let want = at[axis] + n[axis] * shift - 0.5;
                        assert!(
                            (f32::from(got[c]) - want).abs() <= 1.0,
                            "r={refraction} boost={boost} axis={axis} channel={c} \
                             at ({x},{y}): got {} want {want}",
                            got[c]
                        );
                    }
                }
            }
            assert!(checked > 7000, "only {checked} lens pixels");
        }
    }
}

/// Signed distance of the shader's rounded box for any corner power.
fn sdf_power(p: [f32; 2], half: [f32; 2], radius: f32, power: f32) -> f32 {
    let q = [
        p[0].abs() - (half[0] - radius),
        p[1].abs() - (half[1] - radius),
    ];
    let o = [q[0].max(0.0), q[1].max(0.0)];
    let outside = (o[0].powf(power) + o[1].powf(power)).powf(1.0 / power);
    outside + q[0].max(q[1]).min(0.0) - radius
}

#[test]
fn displacement_holds_for_any_window_shape_and_place_in_the_capture() {
    let capture = [256_u32, 200];
    let mut cases = 0;
    for window in [[220_u32, 90], [70, 180], [128, 128]] {
        let free = [capture[0] - window[0], capture[1] - window[1]];
        // Flush with each pair of capture borders, and in the middle.
        for origin in [
            [0, 0],
            free,
            [free[0], 0],
            [0, free[1]],
            [free[0] / 2, free[1] / 2],
        ] {
            // Flush with the window edges, and inset off-centre.
            for (margin, nudge, power) in [(0.0_f32, 0.0_f32, 2.0_f32), (9.0, 5.0, 4.5)] {
                cases += 1;
                let half = [
                    window[0] as f32 / 2.0 - margin,
                    window[1] as f32 / 2.0 - margin,
                ];
                let center = [
                    window[0] as f32 / 2.0 + nudge,
                    window[1] as f32 / 2.0 - nudge,
                ];
                let (radius, bevel) = (24.0, 20.0);
                let resolved = ResolvedShape {
                    center,
                    half_size: half,
                    corner_radius: radius,
                    squircle_power: power,
                    bevel_width: bevel,
                };
                let scene = Scene::new(256, 128, resolved, neutral(0.0, 1.0, 0.6))
                    .placed(capture, window, origin);
                for (axis, paint) in [grey_x as fn(u32, u32) -> [u8; 3], grey_y]
                    .iter()
                    .enumerate()
                {
                    let image = scene.render(paint);
                    for y in 0..window[1] {
                        for x in 0..window[0] {
                            let at = [x as f32 + 0.5, y as f32 + 0.5];
                            let p = [at[0] - center[0], at[1] - center[1]];
                            let d = sdf_power(p, half, radius, power);
                            if d > -0.8 {
                                continue;
                            }
                            let dist = |dx: f32, dy: f32| {
                                sdf_power([p[0] + dx, p[1] + dy], half, radius, power)
                            };
                            let g = [
                                dist(1.0, 0.0) - dist(-1.0, 0.0),
                                dist(0.0, 1.0) - dist(0.0, -1.0),
                            ];
                            let n = g[axis] / g[0].hypot(g[1]).max(1e-4);
                            let shifts = spec_channels(edge_t(d, bevel), 1.0, 0.6, bevel);
                            let got = image.rgba(x, y);
                            for (c, shift) in shifts.iter().enumerate() {
                                // Past the capture border the border texel repeats.
                                let sampled = (origin[axis] as f32 + at[axis] + n * shift)
                                    .clamp(0.5, capture[axis] as f32 - 0.5);
                                let want = sampled - 0.5;
                                assert!(
                                    (f32::from(got[c]) - want).abs() <= 1.0,
                                    "window={window:?} origin={origin:?} power={power} \
                                     axis={axis} channel={c} at ({x},{y}): got {} want {want}",
                                    got[c]
                                );
                            }
                        }
                    }
                }
            }
        }
    }
    assert_eq!(cases, 30);
}

#[test]
fn outside_colour_shows_inside_the_rim_only() {
    let scene = Scene::new(
        128,
        128,
        shape(128, 40.0, 12.0, 14.0),
        neutral(0.0, 1.0, 0.0),
    );
    let inside = |x: u32, y: u32| (24..104).contains(&x) && (24..104).contains(&y);
    let image = scene.render(|x, y| if inside(x, y) { GREEN } else { RED });
    for (x, y) in [(25, 64), (102, 64), (64, 25), (64, 102)] {
        assert_eq!(image.rgba(x, y), [255, 0, 0, 255], "rim ({x},{y})");
    }
    assert_eq!(image.rgba(64, 64), [0, 255, 0, 255]);
}

#[test]
fn rim_reads_capture_pixels_beyond_the_window() {
    // The window covers capture pixels 64..192.
    let scene = Scene::new(
        256,
        128,
        shape(128, 64.0, 12.0, 14.0),
        neutral(0.0, 1.0, 0.0),
    );
    let inside = |x: u32, y: u32| (64..192).contains(&x) && (64..192).contains(&y);
    let image = scene.render(|x, y| if inside(x, y) { GREEN } else { RED });
    for (x, y) in [(1, 64), (126, 64), (64, 1), (64, 126)] {
        assert_eq!(image.rgba(x, y), [255, 0, 0, 255], "rim ({x},{y})");
    }
    assert_eq!(image.rgba(64, 64), [0, 255, 0, 255]);
}

#[test]
fn window_flush_with_the_capture_border_stays_opaque_and_solid() {
    for frost in [0.0, 1.0] {
        let look = neutral(frost, 1.0, 1.0);
        let image =
            Scene::new(128, 128, shape(128, 65.0, 0.0, 14.0), look).render(|_, _| [200, 120, 40]);
        for y in 0..128 {
            for x in 0..128 {
                let got = image.rgba(x, y);
                let close = got
                    .iter()
                    .zip([200_u8, 120, 40, 255])
                    .all(|(a, b)| a.abs_diff(b) <= 2);
                assert!(close, "frost={frost} ({x},{y}): {got:?}");
            }
        }
    }
}

#[test]
fn blur_stays_on_the_window_and_fades_out_by_the_clarity_formula() {
    // Outside the window is red, inside green: sharp samples past the edge read red while
    // blurred ones must stay green, so red is exactly the sharp share.
    let inside = |x: u32, y: u32| (64..192).contains(&x) && (64..192).contains(&y);
    // Wider than any real bevel, so that weak refraction still reaches past the window.
    let bevel = 60.0;
    for refraction in [0.0_f32, 0.1, 0.2, 0.38, 1.0] {
        let look = neutral(1.0, refraction, 0.0);
        let scene = Scene::new(256, 128, shape(128, 64.0, 0.0, bevel), look);
        let image = scene.render(|x, y| if inside(x, y) { GREEN } else { RED });
        // Column 0 is antialiased, so it starts one pixel in.
        let mut checked = 0;
        for x in 1..8 {
            let edge = edge_t(-(x as f32 + 0.5), bevel);
            // Only where the whole cubic footprint is outside the window, or nothing moves.
            if refraction > 0.0 && spec_shift(edge, refraction, bevel) < x as f32 + 2.5 {
                continue;
            }
            checked += 1;
            let clarity = 0.9 * edge * edge * (refraction * 2.2).min(1.0);
            let [r, g, ..] = image.rgba(x, 64);
            let want = clarity * 255.0;
            assert!(
                (f32::from(r) - want).abs() <= 4.0 && (f32::from(g) - 255.0 + want).abs() <= 4.0,
                "refraction={refraction} x={x}: got r={r} g={g}, want r={want}"
            );
        }
        assert!(
            checked >= 2,
            "refraction={refraction}: only {checked} pixels"
        );
    }
}

/// Mean difference between the two phases of 2 px vertical stripes along one row.
fn contrast(image: &Image, y: u32) -> f32 {
    let mut sum = [0.0_f32; 2];
    for x in 40..88 {
        sum[(x / 2 % 2) as usize] += f32::from(image.rgba(x, y)[1]);
    }
    (sum[0] - sum[1]).abs() / 24.0
}

#[test]
fn frosted_rim_is_sharper_than_the_centre_only_when_refracting() {
    let stripes = |x: u32, _: u32| [if x / 2 % 2 == 0 { 30 } else { 170 }; 3];
    let preset = LookParams::from_preset(GlassPreset::Frosted);
    let flat = LookParams {
        refraction: 0.0,
        ..preset
    };
    for (name, look, sharper) in [
        ("neutral refraction 1", neutral(0.72, 1.0, 0.0), true),
        ("neutral refraction 0", neutral(0.72, 0.0, 0.0), false),
        ("stock frosted", preset.resolve(0.5), true),
        ("stock frosted refraction 0", flat.resolve(0.5), false),
    ] {
        // Rows 25 and 102 sit 1.5 px inside the top and bottom edges; the stripes run
        // along the displacement there.
        let image = Scene::new(128, 128, shape(128, 40.0, 12.0, 8.0), look).render(stripes);
        let centre = contrast(&image, 64);
        for y in [25, 102] {
            let rim = contrast(&image, y);
            if sharper {
                assert!(
                    rim > centre + 15.0,
                    "{name} row {y}: rim {rim} centre {centre}"
                );
            } else {
                assert!(
                    rim < centre + 6.0,
                    "{name} row {y}: rim {rim} centre {centre}"
                );
            }
        }
    }
}

#[test]
fn alpha_and_shadow_do_not_depend_on_refraction() {
    let render = |refraction| {
        let mut scene = Scene::new(
            128,
            128,
            shape(128, 48.0, 16.0, 10.0),
            neutral(0.5, refraction, 0.5),
        );
        scene.shadow_opacity = 0.4;
        scene.render(|_, _| [90, 90, 90])
    };
    let (flat, bent) = (render(0.0), render(1.0));
    for y in 0..128 {
        for x in 0..128 {
            assert_eq!(flat.rgba(x, y)[3], bent.rgba(x, y)[3], "alpha at ({x},{y})");
        }
    }
}

fn assert_same(a: &Image, b: &Image, what: &str, at: impl Fn(u32, u32) -> bool) {
    let mut checked = 0;
    for y in 0..128 {
        for x in 0..128 {
            if at(x, y) {
                checked += 1;
                assert_eq!(a.rgba(x, y), b.rgba(x, y), "{what} at ({x},{y})");
            }
        }
    }
    assert!(checked > 1000, "{what}: only {checked} pixels");
}

/// Detailed enough that any change of sampling or blur shows.
fn checker(x: u32, y: u32) -> [u8; 3] {
    let on = (x / 3 + y / 5).is_multiple_of(2);
    [if on { 220 } else { 20 }, (x * 2) as u8, (y * 2) as u8]
}

#[test]
fn interior_ignores_refraction_and_a_flat_look_ignores_the_bevel() {
    for frost in [0.0, 0.1, 0.35, 0.72, 1.0] {
        let render = |refraction, bevel| {
            let look = neutral(frost, refraction, 1.0);
            Scene::new(128, 128, shape(128, 56.0, 16.0, bevel), look).render(checker)
        };
        let flat = render(0.0, 14.0);
        let all = |x: u32, y: u32| (9..119).contains(&x) && (9..119).contains(&y);
        for bevel in [0.0, 1.0, 40.0] {
            assert_same(&flat, &render(0.0, bevel), "flat look", all);
        }
        // Deeper than the 14 px bevel.
        let deep = |x: u32, y: u32| (23..105).contains(&x) && (23..105).contains(&y);
        for refraction in [0.05, 0.38, 1.0] {
            assert_same(&flat, &render(refraction, 14.0), "interior", deep);
        }
        // No bevel at all: nothing to bend anywhere inside the antialiased edge.
        let inner = |x: u32, y: u32| {
            let p = [x as f32 + 0.5 - 64.0, y as f32 + 0.5 - 64.0];
            sdf(p, [56.0; 2], 16.0) <= -1.0
        };
        assert_same(&flat, &render(1.0, 0.0), "zero bevel", inner);
    }
}

#[test]
fn hostile_look_values_render_as_their_bounded_ones() {
    let preset = LookParams::from_preset(GlassPreset::Frosted);
    let render = |look: LookParams| {
        Scene::new(128, 128, shape(128, 56.0, 16.0, 14.0), look.resolve(0.5)).render(checker)
    };
    let mut cases = 0;
    for (value, bounded) in [
        (f32::NAN, 0.0),
        (f32::INFINITY, 0.0),
        (f32::NEG_INFINITY, 0.0),
        (-3.0, 0.0),
        (9.0, 1.0),
    ] {
        for set in [
            (|l: &mut LookParams, v| l.refraction = v) as fn(&mut LookParams, f32),
            |l, v| l.dispersion = v,
            |l, v| l.frost = v,
        ] {
            cases += 1;
            let (mut hostile, mut clean) = (preset, preset);
            set(&mut hostile, value);
            set(&mut clean, bounded);
            assert_same(&render(hostile), &render(clean), "hostile look", |_, _| {
                true
            });
        }
    }
    assert_eq!(cases, 15);
}

#[test]
fn a_one_texel_capture_renders_solid() {
    let scene = Scene::new(
        128,
        128,
        shape(128, 65.0, 0.0, 14.0),
        neutral(0.0, 1.0, 1.0),
    )
    .placed([1, 1], [128, 128], [0, 0]);
    // The window is stretched over the single texel.
    let scene = Scene {
        uv: [0.0, 0.0, 1.0, 1.0],
        ..scene
    };
    let image = scene.render(|_, _| [200, 120, 40]);
    for y in 0..128 {
        for x in 0..128 {
            assert_eq!(image.rgba(x, y), [200, 120, 40, 255], "({x},{y})");
        }
    }
}
