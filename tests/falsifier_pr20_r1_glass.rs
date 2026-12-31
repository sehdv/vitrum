//! Regression guards for the glass types: documented preset numbers and finite shader output.
#![allow(warnings, clippy::all)]

use std::collections::BTreeSet;

use vitrum::{
    DropShadow, GlassConstants, GlassPattern, GlassPreset, GpuLens, LookParams, MAX_LENSES,
    PresetRegistry, ResolvedLook, ResolvedShape, SurfaceRelief, ToneMode, parse_look_config,
};
use windows::Win32::Foundation::HMODULE;
use windows::Win32::Graphics::Direct3D::Fxc::{D3DCOMPILE_OPTIMIZATION_LEVEL3, D3DCompile};
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE, D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP, D3D_FEATURE_LEVEL_11_0,
    D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST, ID3DBlob,
};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_R32G32B32A32_FLOAT, DXGI_SAMPLE_DESC,
};
use windows_core::PCSTR;

// The shader is not public; the module holds nothing but the shader texts.
#[path = "../src/hlsl_sources.rs"]
mod hlsl_sources;

const README: &str = include_str!("../README.md");

/// The rows of the README's preset table, each split into its trimmed cells.
fn preset_rows() -> Vec<Vec<String>> {
    let mut lines = README
        .lines()
        .skip_while(|l| !l.starts_with("| Preset |"))
        .take_while(|l| l.starts_with('|'));
    let header = lines.next().expect("the README has a preset table");
    let cells = |line: &str| -> Vec<String> {
        line.trim()
            .trim_matches('|')
            .split('|')
            .map(|c| c.trim().trim_matches('`').to_owned())
            .collect()
    };
    assert_eq!(
        cells(header),
        [
            "Preset",
            "Frost",
            "Tint",
            "Refraction",
            "Dispersion",
            "Tone",
            "Pattern"
        ],
        "columns of the preset table"
    );
    lines.skip(1).map(cells).collect()
}

/// `SeaGlass` as `sea_glass`.
fn snake(name: &str) -> String {
    let mut out = String::new();
    for (i, c) in name.chars().enumerate() {
        if c.is_ascii_uppercase() && i > 0 {
            out.push('_');
        }
        out.push(c.to_ascii_lowercase());
    }
    out
}

fn documented_tint(name: &str) -> f32 {
    let rows = preset_rows();
    let row = rows
        .iter()
        .find(|r| r[0] == name)
        .unwrap_or_else(|| panic!("the README has no row for {name}"));
    row[2].parse().expect("a number")
}

#[test]
fn readme_states_the_strengthened_tints() {
    // The planned numbers; the shipped presets have them already.
    for (name, preset, tint) in [
        ("SeaGlass", GlassPreset::SeaGlass, 0.50_f32),
        ("Cobalt", GlassPreset::Cobalt, 0.58),
    ] {
        assert_eq!(LookParams::from_preset(preset).tint, tint, "{name}");
        assert_eq!(documented_tint(name), tint, "README tint of {name}");
    }
}

#[test]
fn readme_preset_table_matches_every_builtin() {
    let rows = preset_rows();
    let registry = PresetRegistry::with_builtins();
    let mut wrong = Vec::new();
    let mut names = BTreeSet::new();
    for row in &rows {
        assert_eq!(row.len(), 7, "{row:?}");
        let name = snake(&row[0]);
        let look = registry
            .get(&name)
            .unwrap_or_else(|| panic!("{name} is documented but not registered"));
        assert_eq!(
            parse_look_config(&format!("preset = \"{name}\"")),
            look,
            "{name} in the text configuration"
        );
        for (column, value) in [
            (1, look.frost),
            (2, look.tint),
            (3, look.refraction),
            (4, look.dispersion),
        ] {
            let stated: f32 = row[column].parse().expect("a number");
            if (stated - value).abs() > 0.0005 {
                wrong.push(format!("{name} column {column}: {stated}, code {value}"));
            }
        }
        for (column, value) in [
            (5, format!("{:?}", look.tone)),
            (6, format!("{:?}", look.surface.pattern)),
        ] {
            if row[column] != value {
                wrong.push(format!(
                    "{name} column {column}: {}, code {value}",
                    row[column]
                ));
            }
        }
        assert!(names.insert(name), "{row:?} is listed twice");
    }
    let registered: BTreeSet<String> = registry.names().iter().map(|n| n.to_string()).collect();
    assert_eq!(names, registered, "documented and registered presets");
    assert_eq!(rows.len(), 23);
    assert!(wrong.is_empty(), "README differs: {wrong:#?}");
}

const SIZE: u32 = 96;
type Paint = fn(u32, u32) -> [u8; 3];

/// Draws the shipped shader into a float target, where NaN and out-of-range values survive.
struct Rig {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    vs: ID3D11VertexShader,
    ps: ID3D11PixelShader,
    sampler: ID3D11SamplerState,
}

fn compile(source: &str, entry: PCSTR, target: PCSTR) -> Vec<u8> {
    let mut code: Option<ID3DBlob> = None;
    // SAFETY: `source` and the NUL-terminated literals outlive the call; `code` is a local slot.
    unsafe {
        D3DCompile(
            source.as_ptr().cast(),
            source.len(),
            PCSTR::null(),
            None,
            None,
            entry,
            target,
            D3DCOMPILE_OPTIMIZATION_LEVEL3,
            0,
            &mut code,
            None,
        )
        .expect("shader compiles");
        let blob = code.expect("bytecode");
        std::slice::from_raw_parts(blob.GetBufferPointer().cast::<u8>(), blob.GetBufferSize())
            .to_vec()
    }
}

impl Rig {
    fn new(driver: D3D_DRIVER_TYPE, source: &str) -> windows_core::Result<Self> {
        let (mut device, mut context) = (None, None);
        // SAFETY: the out-pointers are valid local slots.
        unsafe {
            D3D11CreateDevice(
                None,
                driver,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                Some(&[D3D_FEATURE_LEVEL_11_0]),
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )?;
        }
        let device: ID3D11Device = device.expect("device");
        let vs_code = compile(
            hlsl_sources::FULLSCREEN_VS_HLSL,
            windows_core::s!("vs_main"),
            windows_core::s!("vs_5_0"),
        );
        let ps_code = compile(
            source,
            windows_core::s!("ps_glass"),
            windows_core::s!("ps_5_0"),
        );
        let (mut vs, mut ps, mut sampler) = (None, None, None);
        let desc = D3D11_SAMPLER_DESC {
            Filter: D3D11_FILTER_MIN_MAG_MIP_LINEAR,
            AddressU: D3D11_TEXTURE_ADDRESS_CLAMP,
            AddressV: D3D11_TEXTURE_ADDRESS_CLAMP,
            AddressW: D3D11_TEXTURE_ADDRESS_CLAMP,
            ComparisonFunc: D3D11_COMPARISON_NEVER,
            MaxLOD: f32::MAX,
            ..Default::default()
        };
        // SAFETY: the bytecode comes from the compiler and every out-pointer is a local slot.
        unsafe {
            device.CreateVertexShader(&vs_code, None, Some(&mut vs))?;
            device.CreatePixelShader(&ps_code, None, Some(&mut ps))?;
            device.CreateSamplerState(&desc, Some(&mut sampler))?;
        }
        Ok(Self {
            device,
            context: context.expect("context"),
            vs: vs.expect("vertex shader"),
            ps: ps.expect("pixel shader"),
            sampler: sampler.expect("sampler"),
        })
    }

    fn texture(
        &self,
        format: DXGI_FORMAT,
        usage: D3D11_USAGE,
        bind: u32,
        cpu: u32,
        paint: Option<Paint>,
    ) -> ID3D11Texture2D {
        let desc = D3D11_TEXTURE2D_DESC {
            Width: SIZE,
            Height: SIZE,
            MipLevels: 1,
            ArraySize: 1,
            Format: format,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: usage,
            BindFlags: bind,
            CPUAccessFlags: cpu,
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
        let init = data.as_ref().map(|d| D3D11_SUBRESOURCE_DATA {
            pSysMem: d.as_ptr().cast(),
            SysMemPitch: SIZE * 4,
            SysMemSlicePitch: 0,
        });
        let mut texture = None;
        // SAFETY: `data`, when given, holds SIZE x SIZE BGRA texels and outlives the call.
        unsafe {
            self.device
                .CreateTexture2D(
                    &desc,
                    init.as_ref().map(std::ptr::from_ref),
                    Some(&mut texture),
                )
                .expect("texture");
        }
        texture.expect("texture")
    }

    fn backdrop(&self, paint: Paint) -> ID3D11ShaderResourceView {
        let texture = self.texture(
            DXGI_FORMAT_B8G8R8A8_UNORM,
            D3D11_USAGE_DEFAULT,
            D3D11_BIND_SHADER_RESOURCE.0 as u32,
            0,
            Some(paint),
        );
        let mut view = None;
        // SAFETY: the texture was created with the shader resource bind flag.
        unsafe {
            self.device
                .CreateShaderResourceView(&texture, None, Some(&mut view))
                .expect("view");
        }
        view.expect("view")
    }

    /// RGBA floats of every pixel over a sharp and a blurred image.
    fn draw(
        &self,
        sharp: &ID3D11ShaderResourceView,
        blurred: &ID3D11ShaderResourceView,
        constants: &GlassConstants,
    ) -> Vec<f32> {
        let format = DXGI_FORMAT_R32G32B32A32_FLOAT;
        let target = self.texture(
            format,
            D3D11_USAGE_DEFAULT,
            D3D11_BIND_RENDER_TARGET.0 as u32,
            0,
            None,
        );
        let staging = self.texture(
            format,
            D3D11_USAGE_STAGING,
            0,
            D3D11_CPU_ACCESS_READ.0 as u32,
            None,
        );
        let desc = D3D11_BUFFER_DESC {
            ByteWidth: std::mem::size_of::<GlassConstants>() as u32,
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
            ..Default::default()
        };
        let init = D3D11_SUBRESOURCE_DATA {
            pSysMem: std::ptr::from_ref(constants).cast(),
            ..Default::default()
        };
        let viewport = D3D11_VIEWPORT {
            Width: SIZE as f32,
            Height: SIZE as f32,
            MaxDepth: 1.0,
            ..Default::default()
        };
        let (mut rtv, mut buffer) = (None, None);
        let mut map = D3D11_MAPPED_SUBRESOURCE::default();
        let mut out = Vec::with_capacity((SIZE * SIZE * 4) as usize);
        // SAFETY: every object belongs to this device, `constants` outlives the buffer creation,
        // and the mapped rows are read within `RowPitch` before the unmap.
        unsafe {
            self.device
                .CreateRenderTargetView(&target, None, Some(&mut rtv))
                .expect("target view");
            self.device
                .CreateBuffer(&desc, Some(&init), Some(&mut buffer))
                .expect("constants");
            let c = &self.context;
            c.IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            c.RSSetViewports(Some(&[viewport]));
            c.OMSetRenderTargets(Some(&[rtv]), None);
            c.VSSetShader(&self.vs, None);
            c.PSSetShader(&self.ps, None);
            c.PSSetConstantBuffers(0, Some(&[buffer]));
            c.PSSetSamplers(0, Some(&[Some(self.sampler.clone())]));
            c.PSSetShaderResources(0, Some(&[Some(sharp.clone()), Some(blurred.clone())]));
            c.Draw(3, 0);
            c.CopyResource(&staging, &target);
            c.Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut map))
                .expect("map");
            for y in 0..SIZE as usize {
                let row = map
                    .pData
                    .cast::<u8>()
                    .add(y * map.RowPitch as usize)
                    .cast::<f32>();
                out.extend_from_slice(std::slice::from_raw_parts(row, SIZE as usize * 4));
            }
            c.Unmap(&staging, 0);
        }
        out
    }
}

/// The software rasteriser, which every machine has, and the graphics card where there is one.
fn rigs(source: &str) -> Vec<Rig> {
    let mut rigs = vec![Rig::new(D3D_DRIVER_TYPE_WARP, source).expect("WARP device")];
    rigs.extend(Rig::new(D3D_DRIVER_TYPE_HARDWARE, source).ok());
    rigs
}

const HALF: f32 = 40.0;
const BEVEL: f32 = 10.0;

fn constants(look: ResolvedLook, surface: [f32; 4], lens: bool) -> GlassConstants {
    let c = SIZE as f32 / 2.0;
    let mut lenses = [GpuLens::default(); MAX_LENSES];
    lenses[0] = GpuLens {
        rect: [c, c, 20.0, 10.0],
        params: [10.0, 0.9, 1.4, 1.2],
        tint: [0.2, 0.4, 0.9, 0.5],
    };
    GlassConstants::build(
        (SIZE, SIZE),
        [0.0, 0.0, 1.0, 1.0],
        ResolvedShape {
            center: [c, c],
            half_size: [HALF; 2],
            corner_radius: 12.0,
            squircle_power: 2.0,
            bevel_width: BEVEL,
        },
        DropShadow {
            opacity: 0.4,
            blur_px: 8.0,
            offset_y_px: 3.0,
        },
        look,
        lenses,
        u32::from(lens),
        Some([30.0, 30.0]),
        1.0,
        1.0,
    )
    .with_surface(surface)
}

/// The sampled backdrop alone, with full bending and colour split.
fn neutral() -> ResolvedLook {
    ResolvedLook {
        frost: 0.2,
        tint_rgb: [0.0; 3],
        tint_alpha: 0.0,
        refraction: 1.0,
        dispersion: 1.0,
        saturation: 1.0,
        rim_light: 0.0,
        grain: 0.0,
        ..LookParams::from_preset(GlassPreset::Liquid).resolve(0.5)
    }
}

fn noise(x: u32, y: u32) -> [u8; 3] {
    let v = (x * 73 + y * 151 + x * y * 7) % 5;
    [
        if v < 2 { 0 } else { 255 },
        (v * 63) as u8,
        if v % 2 == 0 { 255 } else { 0 },
    ]
}

fn plain(_: u32, _: u32) -> [u8; 3] {
    [204, 102, 51]
}

/// Every pattern with ordinary, extreme and broken numbers.
fn surfaces() -> Vec<(String, [f32; 4])> {
    let mut out = Vec::new();
    for pattern in GlassPattern::ALL {
        for scale in [f32::NAN, -1.0, 4.0, 13.7, 96.0, f32::MAX] {
            for depth in [f32::NAN, f32::MIN_POSITIVE, 0.35, f32::INFINITY, 9.0] {
                for angle in [0.0, -1e-10, 45.0, 1234.5, f32::MAX, f32::NAN] {
                    let relief = SurfaceRelief::new(pattern, scale, depth, angle);
                    let name = format!("{relief:?}");
                    out.push((format!("{name} bounded"), relief.to_gpu()));
                    // The same numbers without `to_gpu`, which the constants bound themselves.
                    out.push((
                        format!("{name} raw"),
                        [pattern.id() as f32, scale, depth, angle],
                    ));
                }
            }
        }
    }
    out
}

#[test]
fn keeps_every_pattern_finite_and_in_range() {
    let surfaces = surfaces();
    assert_eq!(surfaces.len(), 11 * 6 * 5 * 6 * 2);
    let presets = GlassPreset::ALL.map(|p| LookParams::from_preset(p).resolve(0.5));
    let mut drawn = 0;
    for rig in rigs(hlsl_sources::VITRUM_GLASS_PS_HLSL) {
        let view = rig.backdrop(noise);
        for (i, (name, surface)) in surfaces.iter().enumerate() {
            let look = presets[i % presets.len()];
            let image = rig.draw(&view, &view, &constants(look, *surface, true));
            for (k, p) in image.chunks_exact(4).enumerate() {
                let at = (k as u32 % SIZE, k as u32 / SIZE);
                assert!(
                    p.iter().all(|v| v.is_finite()),
                    "{name} at {at:?} gives {p:?}"
                );
                assert!(
                    p.iter().all(|v| (-0.01..=1.01).contains(v)),
                    "{name} at {at:?} gives {p:?}"
                );
            }
            drawn += 1;
        }
    }
    assert!(drawn >= surfaces.len(), "only {drawn} images");
}

#[test]
fn keeps_a_plain_backdrop_plain_under_every_pattern() {
    // Glass that only bends cannot change one flat colour, so a NaN that turned to 0 shows here.
    let want = [0.8_f32, 0.4, 0.2];
    let surfaces = surfaces();
    let mut checked = 0_usize;
    for rig in rigs(hlsl_sources::VITRUM_GLASS_PS_HLSL) {
        let view = rig.backdrop(plain);
        for (name, surface) in &surfaces {
            let mut c = constants(neutral(), *surface, false);
            c.shape_params[3] = 0.0;
            let image = rig.draw(&view, &view, &c);
            for y in 0..SIZE as usize {
                for x in 0..SIZE as usize {
                    let mid = SIZE as f32 / 2.0;
                    let off = [x, y].map(|v| (v as f32 + 0.5 - mid).abs());
                    // Clear of the rim's own highlight-free band and the rounded corners.
                    if off[0].max(off[1]) > HALF - 2.0 || off[0].min(off[1]) > HALF - 12.0 {
                        continue;
                    }
                    let i = (y * SIZE as usize + x) * 4;
                    for k in 0..3 {
                        assert!(
                            (image[i + k] - want[k]).abs() <= 0.004,
                            "{name} at ({x},{y}) channel {k}: {}",
                            image[i + k]
                        );
                    }
                    checked += 1;
                }
            }
        }
    }
    assert!(checked > surfaces.len() * 1000, "only {checked} pixels");
}

#[test]
fn keeps_reeded_folds_fading_to_the_blur_at_every_depth() {
    // Shallow glass included: it stretches the image without folding it, and must stay sharp.
    let smooth = |low: f32, high: f32, v: f32| {
        let t = ((v - low) / (high - low)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    let (scale, frost) = (48.0_f32, 0.02_f32);
    let look = ResolvedLook {
        frost,
        refraction: 0.0,
        dispersion: 0.0,
        ..neutral()
    };
    let (mut unfolded, mut folded) = (0, 0);
    for rig in rigs(hlsl_sources::VITRUM_GLASS_PS_HLSL) {
        let sharp = rig.backdrop(|_, _| [51; 3]);
        let blurred = rig.backdrop(|_, _| [204; 3]);
        for depth in [0.1_f32, 0.3, 0.5, 0.55, 0.7, 1.0] {
            let surface = SurfaceRelief::new(GlassPattern::Reeded, scale, depth, 0.0).to_gpu();
            let mut c = constants(look, surface, false);
            c.shape_params[3] = 0.0;
            let image = rig.draw(&sharp, &blurred, &c);
            let shift = |px: f32| {
                let v = px / scale;
                let t = (v - v.floor()) * 2.0 - 1.0;
                -t * 0.19_f32.sqrt() / (1.0 - 0.81 * t * t).sqrt() * depth * 24.0
            };
            for y in 24..72_usize {
                for x in 24..72_usize {
                    // The screen derivative is one difference for each pair of columns.
                    let left = (x - x % 2) as f32 + 0.5 - SIZE as f32 / 2.0;
                    let fold = smooth(0.8, 1.8, (shift(left + 1.0) - shift(left)).abs());
                    let want = 0.2 + 0.6 * smooth(0.0, 0.35, frost).max(fold);
                    let got = image[(y * SIZE as usize + x) * 4];
                    assert!(
                        (got - want).abs() <= 0.012,
                        "depth {depth} at ({x},{y}): {got}, want {want}"
                    );
                    if fold > 0.0 {
                        folded += 1;
                    } else {
                        unfolded += 1;
                    }
                }
            }
        }
    }
    assert!(folded > 100 && unfolded > 1000, "{folded} / {unfolded}");
}
