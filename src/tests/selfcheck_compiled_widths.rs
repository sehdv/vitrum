//! The tapers as the compiled shader draws them, against the written formulas.

use super::*;
use crate::d3d::D3dContext;
use crate::look::{GlassPreset, LookParams};
use crate::surface::{GlassPattern, SurfaceRelief};
use crate::types::TextureRegion;
use windows::Win32::Foundation::HMODULE;
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_WARP, D3D_FEATURE_LEVEL_11_0};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE, D3D11_CREATE_DEVICE_BGRA_SUPPORT,
    D3D11_SDK_VERSION, D3D11_SUBRESOURCE_DATA, D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT,
    D3D11CreateDevice, ID3D11Texture2D,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};

const SIZE: u32 = 256;
const HALF: f32 = 110.0;
const RADIUS: f32 = 20.0;
const BEVEL: f32 = 10.0;
const FLAT: [f32; 4] = [0.0, 24.0, 0.0, 0.0];
const WIDTHS: [&str; 5] = ["0.12", "0.15", "0.20", "0.25", "0.30"];
const PEBBLED: &str = "taper(0.25, d2 - d1)";

/// Scale, depth and angle of the cell pattern cases.
const CELLS: [(f32, f32, f32); 6] = [
    (24.0, 1.0, 0.0),
    (33.0, 0.9, -37.0),
    (48.0, 1.0, 180.0),
    (64.0, 0.6, 245.0),
    (96.0, 1.0, 30.0),
    (400.0, 0.8, 90.0),
];

type Paint = fn(u32, u32) -> [u8; 3];

fn grey_x(x: u32, _: u32) -> [u8; 3] {
    [x as u8; 3]
}

fn grey_y(_: u32, y: u32) -> [u8; 3] {
    [y as u8; 3]
}

fn dark(_: u32, _: u32) -> [u8; 3] {
    [40; 3]
}

fn light(_: u32, _: u32) -> [u8; 3] {
    [200; 3]
}

fn detailed(x: u32, y: u32) -> [u8; 3] {
    let n = (x / 3 * 37 + y / 5 * 91 + (x / 7) * (y / 2) * 13) % 251;
    [n as u8, (n * 3 % 251) as u8, (x ^ y) as u8]
}

/// The hammered taper as the shader writes it, and its width. Read from the source, because it
/// is a matter of looks; `smoothstep` is safe there only while the compiler draws it right.
fn hammered() -> (&'static str, f32) {
    let line = VITRUM_GLASS_PS_HLSL
        .split_once("return nearest * ")
        .expect("hammered line")
        .1;
    let call = line.split_once(';').expect("end of the line").0;
    let width = call.rsplit(", ").nth(1).expect("width");
    let width = width.rsplit('(').next().expect("width");
    (call, width.parse().expect("width"))
}

fn gpu(pattern: GlassPattern, scale: f32, depth: f32, angle: f32) -> [f32; 4] {
    SurfaceRelief::new(pattern, scale, depth, angle).to_gpu()
}

/// No tint, highlights, grain or dispersion: the output is the sampled backdrop.
fn neutral(frost: f32, refraction: f32) -> ResolvedLook {
    ResolvedLook {
        frost,
        tint_rgb: [0.0; 3],
        tint_alpha: 0.0,
        refraction,
        dispersion: 0.0,
        saturation: 1.0,
        rim_light: 0.0,
        grain: 0.0,
        ..LookParams::from_preset(GlassPreset::Liquid).resolve(0.5)
    }
}

/// Every optical effect at once.
fn rich() -> ResolvedLook {
    ResolvedLook {
        refraction: 1.0,
        dispersion: 1.0,
        rim_light: 1.0,
        ..LookParams::from_preset(GlassPreset::Frosted).resolve(0.5)
    }
}

/// The shader source with `from`, which must occur exactly once, replaced.
fn swapped(source: &str, from: &str, to: &str) -> String {
    assert_eq!(
        source.matches(from).count(),
        1,
        "not once in the shader: {from}"
    );
    source.replace(from, to)
}

struct Rig {
    ctx: D3dContext,
    pipeline: GlassPipeline,
}

impl Rig {
    /// A context on the software rasteriser, the same on every machine.
    fn warp() -> D3dContext {
        let mut ctx = D3dContext::new().expect("D3D11 device");
        let (mut device, mut context) = (None, None);
        // SAFETY: the out-pointers are valid local Option slots.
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
        ctx.device = device.expect("WARP device");
        ctx.context = context.expect("WARP context");
        ctx
    }

    fn new() -> Self {
        let ctx = Self::warp();
        let pipeline = GlassPipeline::new(&ctx.device).expect("pipeline");
        Self { ctx, pipeline }
    }

    /// Draws with `source` instead of the shipped shader from now on.
    fn use_source(&mut self, source: &str) {
        self.pipeline.ps =
            create_pixel_shader(&self.ctx.device, source, "ps_glass").expect("variant");
    }

    /// A second rig that draws with `source`.
    fn with(source: &str) -> Self {
        let mut rig = Self::new();
        rig.use_source(source);
        rig
    }

    fn texture(&self, bind: u32, paint: Option<Paint>) -> ID3D11Texture2D {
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
            BindFlags: bind,
            CPUAccessFlags: 0,
            MiscFlags: 0,
        };
        let data: Option<Vec<u8>> = paint.map(|paint| {
            (0..SIZE * SIZE)
                .flat_map(|i| {
                    let [r, g, b] = paint(i % SIZE, i / SIZE);
                    [b, g, r, 255]
                })
                .collect()
        });
        let init = data.as_ref().map(|data| D3D11_SUBRESOURCE_DATA {
            pSysMem: data.as_ptr().cast(),
            SysMemPitch: SIZE * 4,
            SysMemSlicePitch: 0,
        });
        let mut texture = None;
        // SAFETY: `data`, when given, holds SIZE x SIZE BGRA texels and outlives the call.
        unsafe {
            self.ctx
                .device
                .CreateTexture2D(
                    &desc,
                    init.as_ref().map(std::ptr::from_ref),
                    Some(&mut texture),
                )
                .expect("texture");
        }
        texture.expect("texture")
    }

    fn view(&self, paint: Paint) -> ID3D11ShaderResourceView {
        let texture = self.texture(D3D11_BIND_SHADER_RESOURCE.0 as u32, Some(paint));
        let mut view = None;
        // SAFETY: the texture was created with the shader resource bind flag.
        unsafe {
            self.ctx
                .device
                .CreateShaderResourceView(&texture, None, Some(&mut view))
                .expect("source view");
        }
        view.expect("source view")
    }

    /// BGRA pixels of a centred window over `sharp`, with `blur` bound as the blurred image.
    fn render(
        &self,
        [sharp, blur]: [Paint; 2],
        look: ResolvedLook,
        surface: [f32; 4],
        bevel: f32,
    ) -> Vec<u8> {
        let target = self.texture(D3D11_BIND_RENDER_TARGET.0 as u32, None);
        let mut rtv = None;
        // SAFETY: the texture was created with the render target bind flag.
        unsafe {
            self.ctx
                .device
                .CreateRenderTargetView(&target, None, Some(&mut rtv))
                .expect("target view");
        }
        let c = SIZE as f32 / 2.0;
        let constants = GlassConstants::build(
            (SIZE, SIZE),
            [0.0, 0.0, 1.0, 1.0],
            ResolvedShape {
                center: [c, c],
                half_size: [HALF; 2],
                corner_radius: RADIUS,
                squircle_power: 2.0,
                bevel_width: bevel,
            },
            DropShadow {
                opacity: 0.0,
                blur_px: 12.0,
                offset_y_px: 4.0,
            },
            look,
            [GpuLens::default(); MAX_LENSES],
            0,
            None,
            0.0,
            0.0,
        )
        .with_surface(surface);
        self.pipeline
            .draw(
                &self.ctx.context,
                &rtv.expect("target view"),
                &self.view(sharp),
                &self.view(blur),
                (SIZE, SIZE),
                &constants,
            )
            .expect("draw");
        self.ctx
            .readback_region_bgra(
                &target,
                TextureRegion {
                    x: 0,
                    y: 0,
                    width: SIZE,
                    height: SIZE,
                },
            )
            .expect("readback")
    }

    /// How far each pixel's sample moved in x and y, read off two linear ramps.
    fn moves(&self, look: ResolvedLook, surface: [f32; 4], bevel: f32) -> Vec<[f32; 2]> {
        let ramps: [Paint; 2] = [grey_x, grey_y];
        let [gx, gy] = ramps.map(|ramp| self.render([ramp, ramp], look, surface, bevel));
        (0..(SIZE * SIZE) as usize)
            .map(|i| {
                let at = [i % SIZE as usize, i / SIZE as usize];
                [
                    f32::from(gx[i * 4]) - at[0] as f32,
                    f32::from(gy[i * 4]) - at[1] as f32,
                ]
            })
            .collect()
    }
}

/// Pixel centres clear of the rim: index and offset from the shape centre.
fn interior() -> impl Iterator<Item = (usize, [f32; 2])> {
    let inner = HALF - BEVEL - 2.0;
    (0..(SIZE * SIZE) as usize).filter_map(move |i| {
        let c = SIZE as f32 / 2.0;
        let p = [
            (i % SIZE as usize) as f32 + 0.5 - c,
            (i / SIZE as usize) as f32 + 0.5 - c,
        ];
        // A square inside the rounded corners.
        (p[0].abs().max(p[1].abs()) < inner - RADIUS / 2.0).then_some((i, p))
    })
}

fn smooth(low: f32, high: f32, v: f32) -> f32 {
    let t = ((v - low) / (high - low)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The shader's `relief_hash(cell).xy`.
fn hash(cell: [f32; 2]) -> [f32; 2] {
    let [x, y] = cell.map(|v| v as i32 as u32);
    let v = x.wrapping_mul(73_856_093) ^ y.wrapping_mul(19_349_663);
    [11_u32, 5039].map(|add| {
        let mut v = v.wrapping_add(add);
        v = (v ^ (v >> 16)).wrapping_mul(2_654_435_769);
        v = (v ^ (v >> 13)).wrapping_mul(1_540_483_477);
        v ^= v >> 16;
        (v >> 8) as f32 / 16_777_216.0
    })
}

/// The written shift in px of hammered (concave) or pebbled (convex) glass at `p`.
fn cell_shift(
    convex: bool,
    width: f32,
    p: [f32; 2],
    (scale, depth, angle): (f32, f32, f32),
) -> [f32; 2] {
    let (sin, cos) = angle.to_radians().sin_cos();
    let q = [
        (cos * p[0] + sin * p[1]) / scale,
        (cos * p[1] - sin * p[0]) / scale,
    ];
    let base = q.map(f32::floor);
    let (mut nearest, mut d1, mut d2) = ([0.0; 2], 8.0_f32, 8.0_f32);
    for y in -1..=1 {
        for x in -1..=1 {
            let cell = [base[0] + x as f32, base[1] + y as f32];
            let h = hash(cell);
            let off = [0, 1].map(|i| q[i] - (cell[i] + 0.15 + 0.7 * h[i]));
            let d = off[0].hypot(off[1]);
            if d < d1 {
                (d2, d1, nearest) = (d1, d, off);
            } else {
                d2 = d2.min(d);
            }
        }
    }
    let weight = smooth(0.0, width, d2 - d1);
    assert!((0.0..=1.0).contains(&weight));
    let sign = if convex { -1.0 } else { 1.0 };
    let s = nearest.map(|v| sign * v * weight);
    let len = s[0].hypot(s[1]).max(1.0);
    let amp = depth * (scale * 0.5).min(24.0) / len;
    [
        (cos * s[0] - sin * s[1]) * amp,
        (sin * s[0] + cos * s[1]) * amp,
    ]
}

fn check_cells(rig: &Rig, pattern: GlassPattern, width: f32, case: (f32, f32, f32)) {
    let (scale, depth, angle) = case;
    let convex = pattern == GlassPattern::Pebbled;
    let field = rig.moves(neutral(0.0, 0.0), gpu(pattern, scale, depth, angle), BEVEL);
    let (mut worst, mut off) = (0.0_f32, 0);
    for (i, p) in interior() {
        let want = cell_shift(convex, width, p, case);
        let error = (field[i][0] - want[0])
            .abs()
            .max((field[i][1] - want[1]).abs());
        worst = worst.max(error);
        off += u32::from(error > 1.0);
    }
    assert_eq!(
        off, 0,
        "{pattern:?} width={width} scale={scale}: {off} pixels off, worst {worst} px"
    );
}

#[test]
fn cell_patterns_are_drawn_with_the_written_widths() {
    let rig = Rig::new();
    for case in CELLS {
        check_cells(&rig, GlassPattern::Hammered, hammered().1, case);
        check_cells(&rig, GlassPattern::Pebbled, 0.25, case);
    }
}

/// Draws the shader with the given widths written into the cell tapers, hammered first,
/// and checks both patterns. `None` keeps the shipped line.
fn check_widths(pairs: &[[Option<&str>; 2]]) {
    let sources: Vec<String> = pairs
        .iter()
        .map(|[h, p]| {
            // Through markers, so that a width that equals the other one is not hit twice.
            let source = swapped(VITRUM_GLASS_PS_HLSL, hammered().0, "HAMMERED");
            let source = swapped(&source, PEBBLED, "PEBBLED");
            let written = |w: Option<&str>, shipped: &str| {
                w.map_or(shipped.to_string(), |w| format!("taper({w}, d2 - d1)"))
            };
            source
                .replace("HAMMERED", &written(*h, hammered().0))
                .replace("PEBBLED", &written(*p, PEBBLED))
        })
        .collect();
    // Each compile takes seconds and is cached, so do them side by side.
    std::thread::scope(|scope| {
        for source in &sources {
            scope.spawn(move || crate::shader::compile_hlsl(source, "ps_glass", "ps_5_0"));
        }
    });
    let mut rig = Rig::new();
    for ([h, p], source) in pairs.iter().zip(&sources) {
        rig.use_source(source);
        let width = |w: &Option<&str>, shipped: f32| -> f32 {
            w.map_or(shipped, |w| w.parse().expect("width"))
        };
        eprintln!("widths {h:?} {p:?}");
        for case in [CELLS[2], CELLS[4]] {
            check_cells(&rig, GlassPattern::Hammered, width(h, hammered().1), case);
            check_cells(&rig, GlassPattern::Pebbled, width(p, 0.25), case);
        }
    }
}

#[test]
fn cell_patterns_keep_any_written_width() {
    // Each width in hammered alone, in pebbled alone, and in both.
    let pairs: Vec<_> = WIDTHS
        .iter()
        .flat_map(|&w| [[Some(w), None], [None, Some(w)], [Some(w), Some(w)]])
        .collect();
    check_widths(&pairs);
}

#[test]
fn cell_patterns_keep_widths_beyond_the_listed_ones() {
    let pairs: Vec<_> = ["0.05", "0.1", "0.125", "0.24", "0.5", "1.0"]
        .iter()
        .flat_map(|&w| [[Some(w), None], [None, Some(w)], [Some(w), Some(w)]])
        .collect();
    check_widths(&pairs);
}

#[test]
fn taper_is_the_written_curve_for_any_width() {
    let start = VITRUM_GLASS_PS_HLSL.find("float taper(").expect("taper");
    let length = VITRUM_GLASS_PS_HLSL[start..].find("\n}\n").expect("end") + 3;
    let taper = &VITRUM_GLASS_PS_HLSL[start..start + length];
    let widths = [
        "0.001",
        "0.01",
        "0.03125",
        "0.05",
        "0.0625",
        "0.1",
        "0.12",
        "0.125",
        "0.15",
        "0.2",
        "0.24",
        "0.25",
        "0.2500001",
        "0.26",
        "0.3",
        "0.3333333",
        "0.4",
        "0.5",
        "0.75",
        "1.0",
        "1.5",
        "2.0",
        "4.0",
        "8.0",
        "100.0",
    ];
    let mut rig = Rig::new();
    for width in widths {
        // v runs from half a width below 0 to half a width above `width`; the output is
        // squeezed so that a weight outside 0..1 still shows.
        let source = format!(
            "// Unbound, so it reads 0, and the compiler cannot know that.
cbuffer Probe : register(b3) {{ float4 surface; }};
{taper}
float4 ps_probe(float4 pos : SV_Position, float2 uv : TEXCOORD0) : SV_Target {{
    float r = taper({width}, (floor(pos.x) / 128.0 - 0.5) * {width}) * 0.5 + 0.25;
    return float4(r, r, r, 1.0);
}}"
        );
        rig.pipeline.ps = create_pixel_shader(&rig.ctx.device, &source, "ps_probe").expect("probe");
        let got = rig.render([dark, dark], neutral(0.0, 0.0), FLAT, BEVEL);
        for x in 0..SIZE {
            let weight = smooth(0.0, 1.0, x as f32 / 128.0 - 0.5);
            let want = (weight * 0.5 + 0.25) * 255.0;
            let got = f32::from(got[((SIZE / 2 * SIZE + x) * 4) as usize]);
            assert!(
                (got - want).abs() <= 1.0,
                "width={width} x={x}: {got} want {want}"
            );
        }
    }
}

/// Scales from the smallest to the largest, each with several angles and depths.
fn many_cells() -> Vec<(f32, f32, f32)> {
    let angles = [-180.0, -45.0, 13.0, 137.0];
    let cases: Vec<_> = [4.0_f32, 7.5, 50.0, 400.0]
        .iter()
        .flat_map(|&scale| {
            angles
                .iter()
                .enumerate()
                .map(move |(i, &angle)| (scale, [1.0, 0.5, 0.05][i % 3], angle))
        })
        .collect();
    assert_eq!(cases.len(), 16);
    cases
}

#[test]
fn cell_patterns_hold_across_scales_angles_and_depths() {
    let warp = Rig::new();
    // And once on the default adapter, where windows are drawn.
    let ctx = D3dContext::new().expect("D3D11 device");
    let pipeline = GlassPipeline::new(&ctx.device).expect("pipeline");
    let hardware = Rig { ctx, pipeline };
    for rig in [&warp, &hardware] {
        for case in many_cells() {
            check_cells(rig, GlassPattern::Hammered, hammered().1, case);
            check_cells(rig, GlassPattern::Pebbled, 0.25, case);
        }
    }
}

#[test]
fn rim_bend_fades_in_over_a_quarter_of_the_bevel() {
    // The bend is nearly 0 where the taper acts, so a second shader draws the taper
    // times a bend of 1.
    let rig = Rig::new();
    let probe = Rig::with(&swapped(
        VITRUM_GLASS_PS_HLSL,
        "(sin1 * cos2 - cos1 * sin2) / (cos1 * cos2 + sin1 * sin2) / sqrt(1.25)",
        "1.0",
    ));
    for bevel in [6.0_f32, 10.0, 16.0, 24.0, 32.0, 48.0] {
        for (rig, written) in [(&rig, true), (&probe, false)] {
            let field = rig.moves(neutral(0.0, 1.0), FLAT, bevel);
            let row = SIZE / 2;
            for x in 0..SIZE {
                let px = x as f32 + 0.5 - SIZE as f32 / 2.0;
                let d = px.abs() - HALF;
                if d > -1.0 || d < -bevel - 2.0 {
                    continue;
                }
                let edge = (1.0 + d / bevel).clamp(0.0, 1.0);
                let bend = if written {
                    let t = edge.min(0.999);
                    let slope = t.powi(3) / (1.0 - t.powi(4)).powf(0.75);
                    let incident = slope.atan();
                    (incident - (incident.sin() / 1.5).asin()).tan() / 1.25_f32.sqrt()
                } else {
                    1.0
                };
                let shift = (bend * smooth(0.0, 0.25, edge) * bevel * 1.4).min(24.0);
                let got = field[(row * SIZE + x) as usize][0];
                let want = shift * px.signum();
                // Past the capture the ramp ends.
                if !(0.0..=255.0).contains(&(x as f32 + want)) {
                    continue;
                }
                assert!(
                    (got - want).abs() <= 1.0,
                    "bevel={bevel} written={written} x={x}: moved {got} want {want}"
                );
            }
        }
    }
}

#[test]
fn facet_steps_are_drawn_with_the_written_width() {
    let rig = Rig::new();
    for scale in [33.0_f32, 48.0, 64.0, 96.0, 200.0, 400.0] {
        let surface = gpu(GlassPattern::Prismatic, scale, 1.0, 0.0);
        let field = rig.moves(neutral(0.0, 0.0), surface, BEVEL);
        for (i, p) in interior() {
            let v = p[0] / scale + 0.25;
            let f = (v - v.floor() - 0.5).abs() - 0.25;
            let want = (smooth(-0.03, 0.03, f) * 2.0 - 1.0) * (scale * 0.5).min(24.0);
            let got = field[i][0];
            assert!(
                (got - want).abs() <= 1.0,
                "scale={scale} p={p:?}: moved {got} want {want}"
            );
        }
    }
}

#[test]
fn frost_blends_in_over_its_first_third() {
    let rig = Rig::new();
    for frost in [0.02_f32, 0.07, 0.14, 0.175, 0.21, 0.28, 0.35, 0.6] {
        let got = rig.render([dark, light], neutral(frost, 0.0), FLAT, BEVEL);
        let want = 40.0 + 160.0 * smooth(0.0, 0.35, frost);
        for (i, p) in interior() {
            let got = f32::from(got[i * 4]);
            assert!(
                (got - want).abs() <= 1.0,
                "frost={frost} p={p:?}: {got} want {want}"
            );
        }
    }
}

#[test]
fn folds_fade_to_the_blur_by_the_written_band() {
    let rig = Rig::new();
    let (scale, frost) = (48.0_f32, 0.02);
    // Shallower glass has a softer fold of its own.
    for depth in [0.55_f32, 0.6, 0.7, 0.85, 1.0] {
        let surface = gpu(GlassPattern::Reeded, scale, depth, 0.0);
        let got = rig.render([dark, light], neutral(frost, 0.0), surface, BEVEL);
        let relief = |px: f32| {
            let v = px / scale;
            let t = (v - v.floor()) * 2.0 - 1.0;
            -t * 0.19_f32.sqrt() / (1.0 - 0.81 * t * t).sqrt() * depth * 24.0
        };
        for (i, p) in interior() {
            // `ddx` is one difference for each pair of columns.
            let left = if (i % SIZE as usize) % 2 == 0 {
                p[0]
            } else {
                p[0] - 1.0
            };
            let fold = smooth(0.8, 1.8, (relief(left + 1.0) - relief(left)).abs());
            let want = 40.0 + 160.0 * smooth(0.0, 0.35, frost).max(fold);
            let got = f32::from(got[i * 4]);
            assert!(
                (got - want).abs() <= 2.0,
                "depth={depth} p={p:?}: {got} want {want}"
            );
        }
    }
}

#[test]
fn only_pebbled_glass_changes_its_picture() {
    // The shader as it was: the pebbled taper written as `smoothstep`.
    let source = swapped(
        VITRUM_GLASS_PS_HLSL,
        PEBBLED,
        "smoothstep(0.0, 0.25, d2 - d1)",
    );
    let rig = Rig::new();
    let old = Rig::with(&source);
    for pattern in GlassPattern::ALL {
        for (scale, depth, angle) in CELLS.into_iter().chain(many_cells()) {
            for look in [rich(), neutral(0.0, 0.0)] {
                let surface = gpu(pattern, scale, depth, angle);
                let [new, was] =
                    [&rig, &old].map(|r| r.render([detailed, detailed], look, surface, BEVEL));
                let differ = new
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .zip(was.as_chunks::<4>().0)
                    .filter(|(a, b)| a != b)
                    .count();
                let case = format!("{pattern:?} scale={scale}: {differ} pixels differ");
                if pattern == GlassPattern::Pebbled {
                    assert!(differ > 0, "{case}");
                } else {
                    assert_eq!(differ, 0, "{case}");
                }
            }
        }
    }
}
