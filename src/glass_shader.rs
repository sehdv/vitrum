//! Custom single-pass HLSL liquid and frosted glass pixel shader and GPU pipeline.

use windows::Win32::Graphics::Direct3D::D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_CONSTANT_BUFFER, D3D11_BUFFER_DESC, D3D11_CPU_ACCESS_WRITE, D3D11_SUBRESOURCE_DATA,
    D3D11_USAGE_DYNAMIC, D3D11_VIEWPORT, ID3D11Buffer, ID3D11Device, ID3D11DeviceContext,
    ID3D11PixelShader, ID3D11RenderTargetView, ID3D11SamplerState, ID3D11ShaderResourceView,
    ID3D11VertexShader,
};

use crate::effects::GpuEffects;
use crate::hlsl_sources::VITRUM_GLASS_PS_HLSL;
use crate::lens::{GpuLens, MAX_LENSES};
use crate::liquid::GpuLiquid;
use crate::look::ResolvedLook;
use crate::shader::{
    FULLSCREEN_VS_HLSL, create_constant_buffer, create_linear_clamp_sampler, create_pixel_shader,
    create_vertex_shader, update_constant_buffer,
};
use crate::shape::{DropShadow, ResolvedShape};
use crate::types::CaptureError;

/// 16-byte HLSL-aligned constant buffer uploaded once per rendered frame.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct GlassConstants {
    pub win_size_and_uv_min: [f32; 4],
    pub capture_uv_size: [f32; 4],
    pub shape_rect: [f32; 4],
    pub shape_params: [f32; 4],
    pub shadow_params: [f32; 4],
    pub look_a: [f32; 4],
    pub look_b: [f32; 4],
    pub tint_rgb_and_time: [f32; 4],
    /// Relief as `[pattern id, scale in px, depth, angle in radians]`.
    pub surface: [f32; 4],
    /// Corner shapes, merging, frost gradient and presence.
    pub liquid: GpuLiquid,
    pub lenses: [GpuLens; MAX_LENSES],
}

// 9 * 16 bytes + 48 bytes + 16 * 48 bytes = 960 bytes (exact multiple of 16 for HLSL cbuffer).
const _: () = assert!(std::mem::size_of::<GlassConstants>() == 960);
const _: () = assert!(std::mem::size_of::<GlassConstants>().is_multiple_of(16));

const FLAT_SURFACE: [f32; 4] = [0.0, 24.0, 0.0, 0.0];

/// The solid outline along the pane's edge; the default draws none.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct GlassOutline {
    /// Colour, then the width in px.
    rgbw: [f32; 4],
}

impl GlassOutline {
    /// Bounds the colour to `0..=1` and the width to `0..=65536`; NaN becomes 0.
    #[must_use]
    pub(crate) fn new(rgb: [f32; 3], width_px: f32) -> Self {
        let bound = |v: f32, max: f32| if v.is_nan() { 0.0 } else { v.clamp(0.0, max) };
        let [r, g, b] = rgb.map(|c| bound(c, 1.0));
        Self {
            rgbw: [r, g, b, bound(width_px, 65536.0)],
        }
    }
}

impl GlassConstants {
    /// Builds a sanitized GPU constant buffer from resolved look, shape, shadow, and lenses.
    #[allow(clippy::too_many_arguments)]
    #[must_use]
    pub fn build(
        win_size: (u32, u32),
        capture_uv_rect: [f32; 4],
        shape: ResolvedShape,
        shadow: DropShadow,
        look: ResolvedLook,
        lenses: [GpuLens; MAX_LENSES],
        lens_count: u32,
        cursor_px: Option<[f32; 2]>,
        cursor_sheen: f32,
        time_secs: f32,
    ) -> Self {
        let shadow_s = shadow.sanitized();
        let (cx, cy, c_strength) = match cursor_px {
            Some([x, y]) if x.is_finite() && y.is_finite() => (
                x,
                y,
                if cursor_sheen.is_finite() {
                    cursor_sheen.clamp(0.0, 1.0)
                } else {
                    0.0
                },
            ),
            _ => (0.0, 0.0, 0.0),
        };
        let time = if time_secs.is_finite() {
            time_secs
        } else {
            0.0
        };

        Self {
            win_size_and_uv_min: [
                win_size.0.max(1) as f32,
                win_size.1.max(1) as f32,
                capture_uv_rect[0],
                capture_uv_rect[1],
            ],
            capture_uv_size: [capture_uv_rect[2], capture_uv_rect[3], cx, cy],
            shape_rect: [
                shape.center[0],
                shape.center[1],
                shape.half_size[0],
                shape.half_size[1],
            ],
            shape_params: [
                shape.corner_radius,
                shape.squircle_power,
                shape.bevel_width,
                c_strength,
            ],
            shadow_params: [
                shadow_s[0],
                shadow_s[1],
                shadow_s[2],
                lens_count.min(MAX_LENSES as u32) as f32,
            ],
            look_a: [
                look.frost,
                look.tint_alpha,
                look.refraction,
                look.dispersion,
            ],
            look_b: [
                look.saturation,
                look.rim_light,
                look.grain,
                look.light_weight,
            ],
            tint_rgb_and_time: [look.tint_rgb[0], look.tint_rgb[1], look.tint_rgb[2], time],
            surface: FLAT_SURFACE,
            liquid: GpuLiquid::default(),
            lenses,
        }
    }

    /// Sets the relief. Scale and depth are bounded; any non-finite value gives flat glass.
    #[must_use]
    pub fn with_surface(mut self, surface: [f32; 4]) -> Self {
        let [id, scale, depth, angle] = surface;
        self.surface = if surface.iter().all(|v| v.is_finite()) {
            [id, scale.clamp(4.0, 400.0), depth.clamp(0.0, 1.0), angle]
        } else {
            FLAT_SURFACE
        };
        self
    }

    /// Sets the liquid values, as made by [`LiquidParams::to_gpu`](crate::LiquidParams::to_gpu).
    #[must_use]
    pub fn with_liquid(mut self, liquid: GpuLiquid) -> Self {
        self.liquid = liquid;
        self
    }
}

/// Compiled D3D11 pipeline for Vitrum's single-pass liquid/frosted glass shader.
pub(crate) struct GlassPipeline {
    vs: ID3D11VertexShader,
    ps: ID3D11PixelShader,
    sampler: ID3D11SamplerState,
    cbuffer: ID3D11Buffer,
    effects: ID3D11Buffer,
    outline: GlassOutline,
    outline_cbuffer: ID3D11Buffer,
}

impl GlassPipeline {
    /// Compiles the vertex and glass pixel shaders and allocates the cbuffer and sampler.
    pub(crate) fn new(device: &ID3D11Device) -> Result<Self, CaptureError> {
        Ok(Self {
            vs: create_vertex_shader(device, FULLSCREEN_VS_HLSL, "vs_main")?,
            ps: create_pixel_shader(device, VITRUM_GLASS_PS_HLSL, "ps_glass")?,
            sampler: create_linear_clamp_sampler(device)?,
            cbuffer: create_constant_buffer::<GlassConstants>(device)?,
            effects: create_effects_buffer(device)?,
            outline: GlassOutline::default(),
            outline_cbuffer: create_constant_buffer::<GlassOutline>(device)?,
        })
    }

    /// Uploads the effect values read by every later [`draw`](Self::draw).
    pub(crate) fn set_effects(
        &self,
        context: &ID3D11DeviceContext,
        effects: &GpuEffects,
    ) -> Result<(), CaptureError> {
        update_constant_buffer(context, &self.effects, effects)
    }

    /// Sets the outline that every following draw shows.
    pub(crate) fn set_outline(&mut self, outline: GlassOutline) {
        self.outline = outline;
    }

    /// Executes the single-pass glass composite into `rtv`.
    pub(crate) fn draw(
        &self,
        context: &ID3D11DeviceContext,
        rtv: &ID3D11RenderTargetView,
        sharp_srv: &ID3D11ShaderResourceView,
        blur_srv: &ID3D11ShaderResourceView,
        target_size: (u32, u32),
        constants: &GlassConstants,
    ) -> Result<(), CaptureError> {
        update_constant_buffer(context, &self.cbuffer, constants)?;
        update_constant_buffer(context, &self.outline_cbuffer, &self.outline)?;

        let vp = D3D11_VIEWPORT {
            TopLeftX: 0.0,
            TopLeftY: 0.0,
            Width: target_size.0.max(1) as f32,
            Height: target_size.1.max(1) as f32,
            MinDepth: 0.0,
            MaxDepth: 1.0,
        };
        let unbind: [Option<ID3D11ShaderResourceView>; 2] = [None, None];
        // SAFETY: All bound D3D11 resources belong to this device; SRV slots are unbound
        // immediately after drawing to prevent RTV/SRV aliasing hazards.
        unsafe {
            context.IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            context.RSSetViewports(Some(&[vp]));
            context.OMSetRenderTargets(Some(&[Some(rtv.clone())]), None);
            context.VSSetShader(&self.vs, None);
            context.PSSetShader(&self.ps, None);
            context.PSSetConstantBuffers(0, Some(&[Some(self.cbuffer.clone())]));
            context.PSSetConstantBuffers(1, Some(&[Some(self.effects.clone())]));
            context.PSSetConstantBuffers(2, Some(&[Some(self.outline_cbuffer.clone())]));
            context.PSSetSamplers(0, Some(&[Some(self.sampler.clone())]));
            context
                .PSSetShaderResources(0, Some(&[Some(sharp_srv.clone()), Some(blur_srv.clone())]));
            context.Draw(3, 0);
            context.PSSetShaderResources(0, Some(&unbind));
        }
        Ok(())
    }
}

/// The effect buffer, holding the default from the start so that no draw reads it unwritten.
fn create_effects_buffer(device: &ID3D11Device) -> Result<ID3D11Buffer, CaptureError> {
    let value = GpuEffects::default();
    let desc = D3D11_BUFFER_DESC {
        ByteWidth: std::mem::size_of::<GpuEffects>() as u32,
        Usage: D3D11_USAGE_DYNAMIC,
        BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
        CPUAccessFlags: D3D11_CPU_ACCESS_WRITE.0 as u32,
        ..Default::default()
    };
    let initial = D3D11_SUBRESOURCE_DATA {
        pSysMem: std::ptr::from_ref(&value).cast(),
        ..Default::default()
    };
    let mut buffer = None;
    // SAFETY: `desc` is valid for a dynamic constant buffer and `initial` points to
    // `ByteWidth` bytes that live across the call.
    unsafe { device.CreateBuffer(&desc, Some(&initial), Some(&mut buffer)) }
        .map_err(|e| CaptureError::win("CreateBuffer(effects)", e))?;
    buffer.ok_or(CaptureError::Unsupported("CreateBuffer returned null"))
}

#[cfg(test)]
#[path = "tests/selfcheck_rim_optics.rs"]
mod selfcheck_rim_optics;

#[cfg(test)]
#[path = "tests/selfcheck_corners.rs"]
mod selfcheck_corners;

#[cfg(test)]
#[path = "tests/selfcheck_merge.rs"]
mod selfcheck_merge;

#[cfg(test)]
#[path = "tests/selfcheck_relief.rs"]
mod selfcheck_relief;

#[cfg(test)]
#[path = "tests/selfcheck_relief_creases.rs"]
mod selfcheck_relief_creases;

#[cfg(test)]
#[path = "tests/selfcheck_relief_dispersion.rs"]
mod selfcheck_relief_dispersion;

#[cfg(test)]
#[path = "tests/selfcheck_effect_buffer.rs"]
mod selfcheck_effect_buffer;

#[cfg(test)]
#[path = "tests/selfcheck_effect_film.rs"]
mod selfcheck_effect_film;

#[cfg(test)]
#[path = "tests/selfcheck_effect_film_light.rs"]
mod selfcheck_effect_film_light;

#[cfg(test)]
#[path = "tests/selfcheck_effect_caustics.rs"]
mod selfcheck_effect_caustics;

#[cfg(test)]
#[path = "tests/selfcheck_effect_grain.rs"]
mod selfcheck_effect_grain;

#[cfg(test)]
#[path = "tests/selfcheck_presence.rs"]
mod selfcheck_presence;

#[cfg(test)]
#[path = "tests/selfcheck_outline.rs"]
mod selfcheck_outline;

#[cfg(test)]
#[path = "tests/selfcheck_soft_folds.rs"]
mod selfcheck_soft_folds;

#[cfg(test)]
#[path = "tests/selfcheck_fold_presence.rs"]
mod selfcheck_fold_presence;

#[cfg(test)]
#[path = "tests/selfcheck_compiled_widths.rs"]
mod selfcheck_compiled_widths;

#[cfg(test)]
#[path = "tests/selfcheck_soft_seams.rs"]
mod selfcheck_soft_seams;

#[cfg(test)]
#[path = "tests/selfcheck_fold_full_presence.rs"]
mod selfcheck_fold_full_presence;

#[cfg(test)]
#[path = "tests/selfcheck_lens_frost_gate.rs"]
mod selfcheck_lens_frost_gate;

#[cfg(test)]
#[path = "tests/selfcheck_merged_tint.rs"]
mod selfcheck_merged_tint;

#[cfg(test)]
#[path = "tests/selfcheck_far_member.rs"]
mod selfcheck_far_member;

#[cfg(test)]
#[path = "tests/selfcheck_faint_member.rs"]
mod selfcheck_faint_member;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blur::BlurPyramid;
    use crate::d3d::D3dContext;
    use crate::lens::LensBank;
    use crate::look::{GlassPreset, LookParams};
    use crate::shape::GlassShape;
    use crate::types::TextureRegion;
    use windows::Win32::Graphics::Direct3D11::{
        D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE, D3D11_SUBRESOURCE_DATA,
        D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT,
    };
    use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};

    #[test]
    fn glass_pixel_shader_compiles_cleanly() {
        let bytecode = crate::shader::compile_hlsl(VITRUM_GLASS_PS_HLSL, "ps_glass", "ps_5_0")
            .expect("vitrum glass shader must compile");
        assert!(!bytecode.is_empty());
    }

    #[test]
    fn glass_pipeline_renders_frosted_and_liquid_with_lens_on_gpu() {
        let ctx = D3dContext::new().expect("D3D11 device");
        let w = 128u32;
        let h = 128u32;

        // Split red/green backdrop texture.
        let mut pixels: Vec<u8> = Vec::with_capacity((w * h * 4) as usize);
        for _y in 0..h {
            for x in 0..w {
                if x < w / 2 {
                    pixels.extend_from_slice(&[20u8, 20, 235, 255]);
                } else {
                    pixels.extend_from_slice(&[30u8, 220, 20, 255]);
                }
            }
        }

        let src_desc = D3D11_TEXTURE2D_DESC {
            Width: w,
            Height: h,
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
            pSysMem: pixels.as_ptr().cast(),
            SysMemPitch: w * 4,
            SysMemSlicePitch: 0,
        };
        let mut src_tex = None;
        // SAFETY: `pixels` matches `src_desc`.
        unsafe {
            ctx.device
                .CreateTexture2D(&src_desc, Some(&init), Some(&mut src_tex))
        }
        .expect("src_tex");
        let src_tex = src_tex.expect("non-null src_tex");
        let mut src_srv = None;
        // SAFETY: `src_tex` has SRV bind flag.
        unsafe {
            ctx.device
                .CreateShaderResourceView(&src_tex, None, Some(&mut src_srv))
        }
        .expect("src_srv");
        let src_srv = src_srv.expect("non-null src_srv");

        let dst_desc = D3D11_TEXTURE2D_DESC {
            BindFlags: D3D11_BIND_RENDER_TARGET.0 as u32,
            ..src_desc
        };
        let mut dst_tex = None;
        // SAFETY: Valid render-target texture descriptor.
        unsafe {
            ctx.device
                .CreateTexture2D(&dst_desc, None, Some(&mut dst_tex))
        }
        .expect("dst_tex");
        let dst_tex = dst_tex.expect("non-null dst_tex");
        let mut dst_rtv = None;
        // SAFETY: `dst_tex` has RTV bind flag.
        unsafe {
            ctx.device
                .CreateRenderTargetView(&dst_tex, None, Some(&mut dst_rtv))
        }
        .expect("dst_rtv");
        let dst_rtv = dst_rtv.expect("non-null dst_rtv");

        let mut blur = BlurPyramid::new(&ctx.device).expect("blur");
        let look = LookParams::from_preset(GlassPreset::Frosted).resolve(0.5);
        let (blur_srv, _, _) = blur
            .run(
                &ctx.device,
                &ctx.context,
                &src_srv,
                (w, h),
                [0.0, 0.0, 1.0, 1.0],
                (w, h),
                look.blur_passes,
                look.blur_offset,
            )
            .expect("blur run");
        let blur_srv = blur_srv.clone();

        let mut lenses = LensBank::new();
        lenses.set(
            0,
            Some(crate::lens::LensSpec::capsule(24.0, 44.0, 80.0, 40.0)),
        );
        for _ in 0..90 {
            lenses.step(1.0 / 60.0);
        }
        let (gpu_lenses, lens_count) = lenses.pack_gpu();

        let shape = GlassShape::RoundedRect {
            x: 8.0,
            y: 8.0,
            width: 112.0,
            height: 112.0,
            corner_radius_px: 18.0,
            corner_style: crate::shape::CornerStyle::Squircle(4.5),
        }
        .resolve(w, h);
        let shadow = DropShadow {
            opacity: 0.4,
            blur_px: 12.0,
            offset_y_px: 4.0,
        };
        let constants = GlassConstants::build(
            (w, h),
            [0.0, 0.0, 1.0, 1.0],
            shape,
            shadow,
            look,
            gpu_lenses,
            lens_count,
            Some([64.0, 64.0]),
            0.5,
            0.0,
        );

        let pipeline = GlassPipeline::new(&ctx.device).expect("glass pipeline");
        pipeline
            .draw(
                &ctx.context,
                &dst_rtv,
                &src_srv,
                &blur_srv,
                (w, h),
                &constants,
            )
            .expect("glass draw");

        let out = ctx
            .readback_region_bgra(
                &dst_tex,
                TextureRegion {
                    x: 0,
                    y: 0,
                    width: w,
                    height: h,
                },
            )
            .expect("readback");

        // Top-left corner (0, 0) is outside the inset RoundedRect -> alpha must be low (shadow/0).
        assert!(
            out[3] < 120,
            "corner outside shape should be mostly transparent, got A={}",
            out[3]
        );
        // Center pixel (64, 64) is inside the frosted glass + lens -> opaque (A == 255) & blended!
        let center = ((64 * w + 64) * 4) as usize;
        assert_eq!(out[center + 3], 255);
        assert!(out[center + 2] > 40 && out[center + 1] > 40);
    }
}
