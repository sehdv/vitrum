//! Regression guards for liquid shapes: the untouched window, merging lenses, rest and docs.
#![allow(warnings, clippy::all)]

use std::time::{Duration, Instant};

use vitrum::{
    DropShadow, GlassConstants, GlassEngine, GlassOptions, GlassPattern, GlassPreset, Hwnd,
    LensBank, LensSpec, LiquidParams, LookParams, PowerPolicy, ResolvedLook, ResolvedShape,
    SurfaceRelief, WindowStatus,
};
use windows::Win32::Foundation::{HMODULE, HWND};
use windows::Win32::Graphics::Direct3D::Fxc::{D3DCOMPILE_OPTIMIZATION_LEVEL3, D3DCompile};
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE, D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP, D3D_FEATURE_LEVEL_11_0,
    D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST, ID3DBlob,
};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_R32G32B32A32_FLOAT, DXGI_SAMPLE_DESC,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, SW_HIDE, SW_SHOWNOACTIVATE, ShowWindow, WS_EX_NOACTIVATE,
    WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};
use windows_core::{PCSTR, w};

// The shader is not public; the module holds nothing but the shader texts.
#[path = "../src/hlsl_sources.rs"]
mod hlsl_sources;

const SIZE: u32 = 192;
const MID: f32 = SIZE as f32 / 2.0;

/// Draws the shipped shader into a float target, where NaN and out-of-range values survive.
struct Rig {
    name: &'static str,
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    vs: ID3D11VertexShader,
    ps: ID3D11PixelShader,
    sampler: ID3D11SamplerState,
}

/// RGBA floats of every pixel.
struct Image(Vec<f32>);

impl Image {
    fn rgb(&self, x: usize, y: usize) -> [f32; 3] {
        let i = (y * SIZE as usize + x) * 4;
        [self.0[i], self.0[i + 1], self.0[i + 2]]
    }

    /// The largest difference of a colour channel among `pixels`, and where; NaN counts as 1.
    fn worst(
        &self,
        other: &Self,
        pixels: impl Iterator<Item = (usize, usize)>,
    ) -> (f32, usize, usize) {
        let mut worst = (0.0, 0, 0);
        let mut seen = 0;
        for (x, y) in pixels {
            seen += 1;
            for (a, b) in self.rgb(x, y).into_iter().zip(other.rgb(x, y)) {
                let d = (a - b).abs();
                let d = if d.is_nan() { 1.0 } else { d };
                if d > worst.0 {
                    worst = (d, x, y);
                }
            }
        }
        assert!(seen > 0, "no pixel compared");
        worst
    }
}

fn everywhere() -> impl Iterator<Item = (usize, usize)> {
    (0..SIZE as usize).flat_map(|y| (0..SIZE as usize).map(move |x| (x, y)))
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
    fn new(
        name: &'static str,
        driver: D3D_DRIVER_TYPE,
        ps_code: &[u8],
    ) -> windows_core::Result<Self> {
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
            device.CreatePixelShader(ps_code, None, Some(&mut ps))?;
            device.CreateSamplerState(&desc, Some(&mut sampler))?;
        }
        Ok(Self {
            name,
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
        grey: Option<u8>,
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
        let data = grey.map(|g| vec![g; (SIZE * SIZE * 4) as usize]);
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

    /// One grey in every pixel, so that bending shows nowhere.
    fn backdrop(&self, grey: u8) -> ID3D11ShaderResourceView {
        let texture = self.texture(
            DXGI_FORMAT_B8G8R8A8_UNORM,
            D3D11_USAGE_DEFAULT,
            D3D11_BIND_SHADER_RESOURCE.0 as u32,
            0,
            Some(grey),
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

    fn draw(&self, sharp: u8, blurred: u8, constants: &GlassConstants) -> Image {
        let (sharp, blurred) = (self.backdrop(sharp), self.backdrop(blurred));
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
            c.PSSetShaderResources(0, Some(&[Some(sharp), Some(blurred)]));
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
        Image(out)
    }
}

/// The software rasteriser, which every machine has, and the graphics card where there is one.
fn rigs() -> Vec<Rig> {
    let code = compile(
        hlsl_sources::VITRUM_GLASS_PS_HLSL,
        windows_core::s!("ps_glass"),
        windows_core::s!("ps_5_0"),
    );
    let mut rigs = vec![Rig::new("WARP", D3D_DRIVER_TYPE_WARP, &code).expect("WARP device")];
    rigs.extend(Rig::new("card", D3D_DRIVER_TYPE_HARDWARE, &code).ok());
    rigs
}

/// The backdrop and nothing else: no bending, tint, light or grain.
fn bare(frost: f32) -> ResolvedLook {
    ResolvedLook {
        frost,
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

/// A pane over the whole target with the lenses of `bank`, packed as the renderer packs them.
fn constants(look: ResolvedLook, bank: &LensBank) -> GlassConstants {
    let (lenses, count) = bank.pack_gpu();
    GlassConstants::build(
        (SIZE, SIZE),
        [0.0, 0.0, 1.0, 1.0],
        ResolvedShape {
            center: [MID; 2],
            half_size: [MID; 2],
            corner_radius: 0.0,
            squircle_power: 2.0,
            bevel_width: 1.0,
        },
        DropShadow {
            opacity: 0.0,
            blur_px: 0.0,
            offset_y_px: 0.0,
        },
        look,
        lenses,
        count,
        None,
        0.0,
        1.0,
    )
}

fn with_merge(c: GlassConstants, bank: &LensBank, merge_px: f32, power: f32) -> GlassConstants {
    let liquid = LiquidParams {
        merge_px,
        lens_corner_power: power,
        ..LiquidParams::default()
    };
    c.with_liquid(liquid.to_gpu(bank.packed_mask(liquid.merge_slots)))
}

fn bank(lenses: &[LensSpec]) -> LensBank {
    let mut bank = LensBank::new();
    for (slot, lens) in lenses.iter().enumerate() {
        bank.set_snapped(slot, Some(*lens));
    }
    bank
}

fn lens(x: f32, y: f32, width: f32, height: f32, tint: [f32; 4]) -> LensSpec {
    let mut spec = LensSpec::capsule(x, y, width, height);
    spec.corner_radius = 8.0;
    spec.tint_rgba = tint;
    spec
}

fn smooth(low: f32, high: f32, v: f32) -> f32 {
    let t = ((v - low) / (high - low)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Slope of a pattern of parallel lines, `v` periods from the centre of the pane.
fn line_slope(pattern: GlassPattern, v: f32) -> f32 {
    let frac = |v: f32| v - v.floor();
    let t = frac(v) * 2.0 - 1.0;
    match pattern {
        GlassPattern::Fluted => t,
        GlassPattern::Reeded => -t * 0.19_f32.sqrt() / (1.0 - 0.81 * t * t).sqrt(),
        GlassPattern::Prismatic => {
            let f = (frac(v + 0.25) - 0.5).abs() - 0.25;
            smooth(-0.03, 0.03, f) * 2.0 - 1.0
        }
        other => panic!("{other:?} has no parallel lines"),
    }
}

/// How many pixels differ from the fold that the glass had before liquid values existed: it
/// starts where neighbouring pixels read 0.8 px apart and is complete at 1.8 px.
fn check_folds(patterns: &[GlassPattern], scales: &[f32], depths: &[f32]) {
    let (mut cases, mut folded, mut flat) = (0, 0, 0);
    let mut wrong = Vec::new();
    let frost = 0.02_f32;
    for rig in rigs() {
        for &pattern in patterns {
            for &scale in scales {
                for &depth in depths {
                    for angle in [0.0_f32, 90.0] {
                        cases += 1;
                        let c = constants(bare(frost), &LensBank::new()).with_surface(
                            SurfaceRelief::new(pattern, scale, depth, angle).to_gpu(),
                        );
                        let image = rig.draw(0, 255, &c);
                        let shift = |px: f32| {
                            line_slope(pattern, px / scale) * depth * (scale * 0.5).min(24.0)
                        };
                        let mut worst = (0.0_f32, 0, 0.0, 0.0);
                        for along in 16..SIZE as usize - 16 {
                            // The screen derivative is one difference for each pair of pixels.
                            let first = (along - along % 2) as f32 + 0.5 - MID;
                            let fold = smooth(0.8, 1.8, (shift(first + 1.0) - shift(first)).abs());
                            let want = smooth(0.0, 0.35, frost).max(fold);
                            let (x, y) = if angle == 0.0 {
                                (along, 60)
                            } else {
                                (60, along)
                            };
                            let got = image.rgb(x, y)[1];
                            if fold > 0.0 {
                                folded += 1;
                            } else {
                                flat += 1;
                            }
                            if !((got - want).abs() <= worst.0) {
                                worst = ((got - want).abs(), along, got, want);
                            }
                        }
                        if !(worst.0 <= 0.02) {
                            wrong.push(format!(
                                "{} {pattern:?} scale {scale} depth {depth} angle {angle}: \
                                 blur {:.3} at {}, want {:.3}",
                                rig.name, worst.2, worst.1, worst.3
                            ));
                        }
                    }
                }
            }
        }
    }
    assert!(cases >= 2 * patterns.len() * scales.len() * depths.len());
    assert!(folded > 100 && flat > 100, "{folded} / {flat}");
    assert!(wrong.is_empty(), "{} of {cases}: {wrong:#?}", wrong.len());
}

#[test]
fn shallow_reeded_glass_without_liquid_values_folds_as_before() {
    // The depths that `keeps_reeded_folds_fading_to_the_blur_at_every_depth` once had.
    check_folds(&[GlassPattern::Reeded], &[48.0], &[0.1, 0.3, 0.5]);
}

#[test]
fn every_depth_of_lined_glass_without_liquid_values_folds_as_before() {
    let depths: Vec<f32> = (1..=20).map(|i| i as f32 / 20.0).collect();
    check_folds(
        &[
            GlassPattern::Fluted,
            GlassPattern::Reeded,
            GlassPattern::Prismatic,
        ],
        &[14.0, 30.0, 48.0, 90.0],
        &depths,
    );
}

#[test]
fn keeps_deep_lined_glass_folding_as_before() {
    check_folds(
        &[
            GlassPattern::Fluted,
            GlassPattern::Reeded,
            GlassPattern::Prismatic,
        ],
        &[14.0, 30.0, 48.0, 90.0],
        &[0.55, 0.7, 1.0],
    );
}

/// Largest change inside a solid lens when the blurred image goes from black to white.
fn blur_in_lens(rig: &Rig, frost: f32) -> f32 {
    let bank = bank(&[lens(46.0, 56.0, 100.0, 80.0, [0.0; 4])]);
    let c = constants(bare(frost), &bank);
    let core = || (64..128).flat_map(|y| (54..138).map(move |x| (x, y)));
    rig.draw(128, 0, &c)
        .worst(&rig.draw(128, 255, &c), core())
        .0
}

#[test]
fn a_clear_look_keeps_the_blur_out_of_its_lenses_without_liquid_values() {
    // A lens takes 0.18 of the look's frost, and no blur up to a frost of 0.01.
    let mut wrong = Vec::new();
    for rig in rigs() {
        for frost in [0.005_f32, 0.0101, 0.02, 0.03, 0.04, 0.05, 0.055] {
            let change = blur_in_lens(&rig, frost);
            if change != 0.0 {
                wrong.push(format!("{} frost {frost}: {change}", rig.name));
            }
        }
        for frost in [0.1_f32, 0.3, 0.7, 1.0] {
            let want = smooth(0.0, 0.35, frost * 0.18);
            let change = blur_in_lens(&rig, frost);
            assert!(
                (change - want).abs() < 0.002,
                "{} frost {frost}: {change}, want {want}",
                rig.name
            );
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Two solid lenses `gap` px apart on one line through the middle; `swap` exchanges the slots.
fn pair(gap: f32, upright: bool, swap: bool, tints: [[f32; 4]; 2]) -> Vec<LensSpec> {
    let (long, wide) = (50.0, 60.0);
    let place = |from: f32, tint| {
        if upright {
            lens(MID - wide / 2.0, from, wide, long, tint)
        } else {
            lens(from, MID - wide / 2.0, long, wide, tint)
        }
    };
    let mut out = vec![
        place(MID - gap / 2.0 - long, tints[0]),
        place(MID + gap / 2.0, tints[1]),
    ];
    if swap {
        out.reverse();
    }
    out
}

/// Pixels well inside the joined shape, from the middle of one lens to that of the other.
fn bridge(upright: bool) -> impl Iterator<Item = (usize, usize)> {
    (76..=116).flat_map(move |along| {
        (90..=102).map(move |across| {
            if upright {
                (across, along)
            } else {
                (along, across)
            }
        })
    })
}

#[test]
fn a_clear_lens_joins_a_tinted_one_without_a_dark_band() {
    for rig in rigs() {
        let bank = bank(&pair(8.0, false, false, [[0.0; 4], [1.0, 1.0, 1.0, 0.8]]));
        let c = constants(bare(0.0), &bank);
        // White glass and clear glass on a white page: nothing darker than the white glass.
        let white = rig.draw(255, 255, &c).rgb(125, 96)[1];
        assert!(white > 0.95, "{}: {white}", rig.name);
        let image = rig.draw(255, 255, &with_merge(c, &bank, 32.0, 2.0));
        for (x, y) in bridge(false) {
            let rgb = image.rgb(x, y);
            assert!(
                rgb.iter().all(|v| *v >= white - 0.01),
                "{}: {rgb:?} at ({x},{y})",
                rig.name
            );
        }
    }
}

#[test]
fn the_colour_of_a_clear_lens_never_shows_in_a_merged_shape() {
    let (mut cases, mut soft, mut cores, mut wrong) = (0, 0, 0, Vec::new());
    for rig in rigs() {
        for merge in [12.0_f32, 32.0, 64.0] {
            for gap in [-10.0, 0.0, merge / 4.0] {
                for (upright, swap) in [(false, false), (false, true), (true, false), (true, true)]
                {
                    for tint in [
                        [1.0, 1.0, 1.0, 0.8],
                        [0.9, 0.1, 0.2, 1.0],
                        [0.1, 0.4, 1.0, 0.4],
                    ] {
                        for page in [255_u8, 128, 20] {
                            cases += 1;
                            let case = format!(
                                "{} merge {merge} gap {gap} upright {upright} swap {swap} \
                                 tint {tint:?} page {page}",
                                rig.name
                            );
                            let image = |clear: [f32; 3], k: f32| {
                                let [r, g, b] = clear;
                                let bank = bank(&pair(gap, upright, swap, [[r, g, b, 0.0], tint]));
                                let c = with_merge(constants(bare(0.0), &bank), &bank, k, 2.0);
                                rig.draw(page, page, &c)
                            };
                            let black = image([0.0; 3], merge);
                            let same = image([tint[0], tint[1], tint[2]], merge);
                            let other = image([1.0 - tint[0], 0.5, 1.0 - tint[2]], merge);
                            for image in [&same, &other] {
                                let worst = black.worst(image, everywhere());
                                if worst.0 > 0.004 {
                                    wrong.push(format!("{case}: {worst:?}"));
                                }
                            }
                            // Every channel runs from the clear lens to the tinted one, with
                            // values of its own in between.
                            let apart = image([0.0; 3], 0.0);
                            let at = |along| if upright { (96, along) } else { (along, 96) };
                            let centre = ((gap + 50.0) / 2.0) as usize;
                            let (cx, cy) = at(96 - centre);
                            let (tx, ty) = at(96 + centre);
                            let (clear, full) = (apart.rgb(cx, cy), apart.rgb(tx, ty));
                            // The middle of one lens is this much further from the other.
                            if gap + 50.0 > merge {
                                cores += 1;
                                for (got, want) in
                                    [(black.rgb(cx, cy), clear), (black.rgb(tx, ty), full)]
                                {
                                    for i in 0..3 {
                                        assert!((got[i] - want[i]).abs() < 0.004, "{case}: core");
                                    }
                                }
                            }
                            let mut between = 0;
                            for (x, y) in bridge(upright) {
                                let rgb = black.rgb(x, y);
                                for i in 0..3 {
                                    let (low, high) =
                                        (clear[i].min(full[i]), clear[i].max(full[i]));
                                    if !(rgb[i] >= low - 0.01 && rgb[i] <= high + 0.01) {
                                        wrong.push(format!(
                                            "{case}: {rgb:?} at ({x},{y}), {clear:?} to {full:?}"
                                        ));
                                        break;
                                    }
                                    if high - low > 0.1
                                        && rgb[i] > low + 0.02
                                        && rgb[i] < high - 0.02
                                    {
                                        between += 1;
                                    }
                                }
                            }
                            let differ = (0..3).any(|i| (clear[i] - full[i]).abs() > 0.1);
                            assert!(
                                !differ || between > 5,
                                "{case}: no soft change of tint ({between})"
                            );
                            soft += usize::from(differ);
                        }
                    }
                }
            }
        }
    }
    assert!(
        cases >= 3 * 3 * 4 * 3 * 3 && soft > cases / 2 && cores > cases / 2,
        "{soft} {cores} / {cases}"
    );
    wrong.truncate(12);
    assert!(wrong.is_empty(), "of {cases}: {wrong:#?}");
}

#[test]
fn a_broken_tint_stays_in_its_own_lens() {
    let mut wrong = Vec::new();
    let mut cases = 0;
    let fine = [0.2, 0.7, 0.3, 0.6];
    for rig in rigs() {
        for swap in [false, true] {
            let image = |tint: [f32; 4]| {
                let bank = bank(&pair(4.0, false, swap, [tint, fine]));
                let c = with_merge(constants(bare(0.0), &bank), &bank, 16.0, 2.0);
                rig.draw(180, 180, &c)
            };
            let good = image([0.0; 4]);
            for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 1e30, -1e30] {
                for channel in 0..4 {
                    for alpha in [0.0, 0.5] {
                        cases += 1;
                        let mut tint = [0.3, 0.3, 0.3, alpha];
                        tint[channel] = bad;
                        // More than the merge distance nearer to the other lens.
                        let far = (80..112).flat_map(|y| (116..144).map(move |x| (x, y)));
                        let worst = image(tint).worst(&good, far);
                        if worst.0 > 0.004 {
                            wrong.push(format!("{} swap {swap} {tint:?}: {worst:?}", rig.name));
                        }
                    }
                }
            }
        }
    }
    assert!(cases >= 2 * 5 * 4 * 2);
    assert!(wrong.is_empty(), "{} of {cases}: {wrong:#?}", wrong.len());
}

#[test]
fn a_member_parked_far_away_leaves_the_others_alone() {
    let (mut cases, mut wrong) = (0, Vec::new());
    let near = [
        lens(40.0, 60.0, 50.0, 60.0, [0.9, 0.1, 0.1, 0.8]),
        lens(98.0, 60.0, 50.0, 60.0, [0.1, 0.1, 0.9, 0.8]),
    ];
    for rig in rigs() {
        for power in [2.0_f32, 5.0, 8.0] {
            let image = |lenses: &[LensSpec]| {
                let bank = bank(lenses);
                let c = with_merge(constants(bare(0.0), &bank), &bank, 32.0, power);
                rig.draw(200, 200, &c)
            };
            let alone = image(&near);
            // The two do join, so there is something to lose.
            assert!(alone.rgb(94, 90)[1] < 0.6, "{:?}", alone.rgb(94, 90));
            for far in [1e3_f32, 3e4, 1e5, 1e6, 1e8, 1e12, 1e20, 1e37] {
                for (x, y) in [(far, 60.0), (-far, 60.0), (60.0, -far), (-far, far)] {
                    for slot in 0..3 {
                        cases += 1;
                        let mut lenses = near.to_vec();
                        lenses.insert(slot, lens(x, y, 50.0, 60.0, [0.1, 0.9, 0.1, 0.8]));
                        let worst = image(&lenses).worst(&alone, everywhere());
                        if worst.0 > 1.0 / 255.0 {
                            wrong.push(format!(
                                "{} power {power} at ({x},{y}) in slot {slot}: {worst:?}",
                                rig.name
                            ));
                        }
                    }
                }
            }
        }
    }
    assert!(cases >= 3 * 8 * 4 * 3);
    assert!(wrong.is_empty(), "{} of {cases}: {wrong:#?}", wrong.len());
}

#[test]
fn the_readme_names_the_type_that_takes_liquid_values() {
    // The call the README describes must exist under that name.
    let _: fn(&GlassEngine, Hwnd, LiquidParams) = GlassEngine::set_liquid;
    let readme = include_str!("../README.md");
    let calls: Vec<&str> = readme
        .split('`')
        .filter(|code| code.ends_with("::set_liquid"))
        .collect();
    assert!(!calls.is_empty(), "the README describes set_liquid");
    for call in calls {
        assert_eq!(call, "GlassEngine::set_liquid");
    }
}

struct TestWindow(HWND);

impl TestWindow {
    fn shown() -> Self {
        // SAFETY: The system `STATIC` class needs no registration; no handle is passed in.
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST,
                w!("STATIC"),
                w!("vitrum-falsifier-liquid"),
                WS_POPUP,
                140,
                140,
                120,
                80,
                None,
                None,
                None,
                None,
            )
        };
        let window = Self(hwnd.expect("create test HWND"));
        window.show(true);
        window
    }

    fn show(&self, on: bool) {
        // SAFETY: Owned window, shown without activating.
        let _ = unsafe { ShowWindow(self.0, if on { SW_SHOWNOACTIVATE } else { SW_HIDE }) };
    }
}

impl Drop for TestWindow {
    fn drop(&mut self) {
        // SAFETY: Owned test window handle.
        let _ = unsafe { DestroyWindow(self.0) };
    }
}

fn wait_until(what: &str, mut done: impl FnMut() -> bool) {
    let limit = Instant::now() + Duration::from_secs(60);
    while !done() {
        assert!(Instant::now() < limit, "{what}");
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// Median time in which the worker passes over the hidden window ten times.
fn ten_turns(engine: &GlassEngine) -> Duration {
    let mut times: Vec<Duration> = (0..9)
        .map(|_| {
            let (start, from) = (Instant::now(), engine.metrics().frames_skipped);
            wait_until("the worker stands still", || {
                engine.metrics().frames_skipped >= from + 10
            });
            start.elapsed()
        })
        .collect();
    times.sort();
    times[4]
}

#[test]
fn presence_set_on_a_hidden_window_lets_the_worker_rest() {
    let window = TestWindow::shown();
    let hwnd = Hwnd::new(window.0.0 as isize).expect("non-null HWND");
    let engine = GlassEngine::start(PowerPolicy::default());
    engine.attach(hwnd, GlassOptions::default());
    wait_until("no first frame", || engine.metrics().frames_rendered > 0);
    window.show(false);
    wait_until("not paused", || {
        matches!(engine.status(hwnd), Some(WindowStatus::Paused(_)))
    });
    let before = ten_turns(&engine);
    for presence in [0.0_f32, 0.5, 1.0] {
        engine.set_liquid(
            hwnd,
            LiquidParams {
                presence,
                ..LiquidParams::default()
            },
        );
        // Several times longer than the fade takes.
        std::thread::sleep(Duration::from_secs(2));
        let after = ten_turns(&engine);
        assert!(
            after * 10 >= before * 7,
            "ten turns took {before:?} at rest and take {after:?} since presence {presence}"
        );
    }
}
