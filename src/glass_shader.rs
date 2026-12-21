//! Custom single-pass HLSL liquid and frosted glass pixel shader and GPU pipeline.

use windows::Win32::Graphics::Direct3D::D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_VIEWPORT, ID3D11Buffer, ID3D11Device, ID3D11DeviceContext, ID3D11PixelShader,
    ID3D11RenderTargetView, ID3D11SamplerState, ID3D11ShaderResourceView, ID3D11VertexShader,
};

use crate::lens::{GpuLens, MAX_LENSES};
use crate::look::ResolvedLook;
use crate::shader::{
    FULLSCREEN_VS_HLSL, create_constant_buffer, create_linear_clamp_sampler, create_pixel_shader,
    create_vertex_shader, update_constant_buffer,
};
use crate::shape::{DropShadow, ResolvedShape};
use crate::types::CaptureError;

/// HLSL pixel shader for Vitrum's single-pass liquid & frosted glass compositor.
pub(crate) const VITRUM_GLASS_PS_HLSL: &str = r#"
#define MAX_LENSES 8

struct GpuLens {
    float4 rect;   // xy = center_px, zw = half_size_px
    float4 params; // x = radius, y = opacity, z = refraction_boost, w = rim_boost
};

cbuffer GlassConstants : register(b0) {
    float4 win_size_and_uv_min; // xy = win_size_px, zw = capture_uv_min
    float4 capture_uv_size;     // xy = capture_uv_size, zw = cursor_px
    float4 shape_rect;          // xy = center_px, zw = half_size_px
    float4 shape_params;        // x = corner_radius, y = squircle_power, z = bevel_width, w = cursor_strength
    float4 shadow_params;       // x = opacity, y = blur_px, z = offset_y_px, w = lens_count
    float4 look_a;              // x = frost, y = tint_alpha, z = refraction, w = dispersion
    float4 look_b;              // x = saturation, y = rim_light, z = grain, w = light_weight
    float4 tint_rgb_and_time;   // xyz = tint_rgb, w = time_secs
    GpuLens lenses[MAX_LENSES];
};

Texture2D    sharp_tex : register(t0);
Texture2D    blur_tex  : register(t1);
SamplerState lin_smp   : register(s0);

struct PsIn {
    float4 pos : SV_Position;
    float2 uv  : TEXCOORD0;
};

float sdf_box(float2 p, float2 half_size, float radius, float power) {
    float2 q = abs(p) - (half_size - radius);
    float2 o = max(q, 0.0);
    float outside;
    if (abs(power - 2.0) < 0.05) {
        outside = length(o);
    } else {
        outside = pow(pow(o.x, power) + pow(o.y, power), 1.0 / power);
    }
    float inside = min(max(q.x, q.y), 0.0);
    return outside + inside - radius;
}

float2 sdf_normal(float2 p, float2 half_size, float radius, float power) {
    const float eps = 1.0;
    float dx = sdf_box(p + float2(eps, 0.0), half_size, radius, power)
             - sdf_box(p - float2(eps, 0.0), half_size, radius, power);
    float dy = sdf_box(p + float2(0.0, eps), half_size, radius, power)
             - sdf_box(p - float2(0.0, eps), half_size, radius, power);
    float2 g = float2(dx, dy);
    float len = max(length(g), 1e-4);
    return g / len;
}

// Interleaved gradient noise (Jimenez 2014) for subtle, zero-banding frosted micro-grain.
float ign(float2 px) {
    return frac(52.9829189 * frac(dot(px, float2(0.06711056, 0.00583715))));
}

float3 sample_backdrop(float2 local_uv, float frost) {
    float2 clamped_local = clamp(local_uv, float2(0.001, 0.001), float2(0.999, 0.999));
    float2 cap_uv = win_size_and_uv_min.zw + clamped_local * capture_uv_size.xy;
    float3 sharp = sharp_tex.SampleLevel(lin_smp, cap_uv, 0).rgb;
    if (frost <= 0.01) {
        return sharp;
    }
    float3 blurred = blur_tex.SampleLevel(lin_smp, clamped_local, 0).rgb;
    float blend = smoothstep(0.0, 0.35, frost);
    return lerp(sharp, blurred, blend);
}

float3 apply_saturation(float3 c, float sat) {
    float luma = dot(c, float3(0.2126, 0.7152, 0.0722));
    return saturate(lerp(float3(luma, luma, luma), c, sat));
}

float3 shade_refract(
    float2 local_uv,
    float2 inv_win,
    float2 normal,
    float dist,
    float bevel,
    float frost,
    float refraction,
    float dispersion
) {
    float edge_t = saturate(1.0 + dist / max(bevel, 1.0));
    // Convex dome derivative gives physically smooth Snell bending near the rim.
    float bend = edge_t * edge_t * (3.0 - 2.0 * edge_t);
    float2 base_shift = -normal * (bend * refraction * bevel * 0.42) * inv_win;

    if (dispersion <= 0.01 || edge_t <= 0.01) {
        return sample_backdrop(local_uv + base_shift, frost);
    }

    float disp = dispersion * 0.22 * edge_t;
    float r = sample_backdrop(local_uv + base_shift * (1.0 + disp), frost).r;
    float g = sample_backdrop(local_uv + base_shift, frost).g;
    float b = sample_backdrop(local_uv + base_shift * (1.0 - disp), frost).b;
    return float3(r, g, b);
}

float4 ps_glass(PsIn i) : SV_Target {
    float2 win_size = max(win_size_and_uv_min.xy, float2(1.0, 1.0));
    float2 inv_win = 1.0 / win_size;
    float2 px = i.uv * win_size;

    float2 p = px - shape_rect.xy;
    float d = sdf_box(p, shape_rect.zw, shape_params.x, shape_params.y);
    float shape_alpha = smoothstep(0.75, -0.75, d);

    // Analytical soft drop shadow outside the main glass shape.
    float shadow_alpha = 0.0;
    if (shadow_params.x > 0.001 && shape_alpha < 0.999) {
        float2 sp = px - (shape_rect.xy + float2(0.0, shadow_params.z));
        float sd = sdf_box(sp, shape_rect.zw, shape_params.x, shape_params.y);
        float blur = max(shadow_params.y, 1.0);
        float t = max(sd, 0.0) / blur;
        shadow_alpha = exp(-t * t * 2.5) * shadow_params.x * (1.0 - shape_alpha);
    }

    if (shape_alpha <= 0.001 && shadow_alpha <= 0.001) {
        return float4(0.0, 0.0, 0.0, 0.0);
    }

    float3 out_rgb = float3(0.0, 0.0, 0.0);
    float out_alpha = shadow_alpha;

    if (shape_alpha > 0.001) {
        float2 n = sdf_normal(p, shape_rect.zw, shape_params.x, shape_params.y);
        float frost = look_a.x;
        float tint_alpha = look_a.y;
        float refraction = look_a.z;
        float dispersion = look_a.w;
        float saturation = look_b.x;
        float rim_light = look_b.y;
        float grain = look_b.z;
        float light_weight = look_b.w;

        float3 col = shade_refract(
            i.uv, inv_win, n, d, shape_params.z, frost, refraction, dispersion
        );
        col = apply_saturation(col, saturation);
        col = lerp(col, tint_rgb_and_time.xyz, tint_alpha);

        // Directional top-left specular rim + crisp 1.5px Fresnel edge stroke.
        float rim_band = smoothstep(-2.2, 0.0, d) * smoothstep(0.8, -0.4, d);
        float bevel_glow = smoothstep(-shape_params.z * 0.65, 0.0, d);
        float dir_light = saturate(dot(n, normalize(float2(-0.55, -0.83))) * 0.5 + 0.5);
        float spec = (rim_band * (0.45 + 0.55 * dir_light) + bevel_glow * 0.10 * dir_light) * rim_light;
        float3 spec_color = lerp(float3(1.0, 1.0, 1.0), float3(1.0, 1.0, 1.0), light_weight);
        col = saturate(col + spec_color * spec * lerp(0.55, 0.80, light_weight));

        // Interactive cursor specular sheen near the pointer.
        if (shape_params.w > 0.001) {
            float cdist = length(px - capture_uv_size.zw);
            float sheen = exp(-(cdist * cdist) / (130.0 * 130.0)) * shape_params.w;
            col = saturate(col + float3(1.0, 1.0, 1.0) * sheen * (0.09 + 0.25 * rim_band));
        }

        // Subtle zero-banding micro-grain for creamy frosted glass.
        if (grain > 0.001) {
            float noise = (ign(px) - 0.5) * grain;
            col = saturate(col + noise);
        }

        // Composite up to MAX_LENSES floating refractive glass pills in the same pass.
        int lens_count = (int)shadow_params.w;
        [unroll]
        for (int idx = 0; idx < MAX_LENSES; idx++) {
            if (idx >= lens_count) {
                break;
            }
            GpuLens lens = lenses[idx];
            float op = lens.params.y;
            if (op <= 0.002) {
                continue;
            }
            float2 lp = px - lens.rect.xy;
            float ld = sdf_box(lp, lens.rect.zw, lens.params.x, 2.0);
            float l_alpha = smoothstep(0.75, -0.75, ld) * op;

            // Soft lens contact shadow on base glass.
            float l_shad = exp(-pow(max(ld, 0.0) / 10.0, 2.0) * 2.0) * 0.18 * op * (1.0 - l_alpha);
            col *= (1.0 - l_shad);

            if (l_alpha > 0.001) {
                float2 ln = sdf_normal(lp, lens.rect.zw, lens.params.x, 2.0);
                float l_bevel = min(min(lens.rect.z, lens.rect.w) * 0.65, 22.0);
                float3 l_col = shade_refract(
                    i.uv,
                    inv_win,
                    ln,
                    ld,
                    l_bevel,
                    frost * 0.35,
                    saturate(refraction * lens.params.z),
                    saturate(dispersion * 1.15)
                );
                l_col = apply_saturation(l_col, saturation * 1.05);
                l_col = lerp(l_col, tint_rgb_and_time.xyz, tint_alpha * 0.55);

                float l_rim = smoothstep(-2.0, 0.0, ld) * smoothstep(0.75, -0.35, ld);
                float l_dir = saturate(dot(ln, normalize(float2(-0.5, -0.86))) * 0.5 + 0.5);
                float l_spec = (l_rim * (0.55 + 0.45 * l_dir) + 0.06) * rim_light * lens.params.w;
                l_col = saturate(l_col + float3(1.0, 1.0, 1.0) * l_spec * 0.65);

                col = lerp(col, l_col, l_alpha);
            }
        }

        // Premultiplied alpha compositing over drop shadow.
        float premul_a = shape_alpha + shadow_alpha * (1.0 - shape_alpha);
        out_rgb = col * shape_alpha;
        out_alpha = premul_a;
    }

    return float4(out_rgb, out_alpha);
}
"#;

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
    pub lenses: [GpuLens; MAX_LENSES],
}

// 8 * 16 bytes + 8 * 32 bytes = 384 bytes (exact multiple of 16 for HLSL cbuffer).
const _: () = assert!(std::mem::size_of::<GlassConstants>() == 384);
const _: () = assert!(std::mem::size_of::<GlassConstants>().is_multiple_of(16));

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
            lenses,
        }
    }
}

/// Compiled D3D11 pipeline for Vitrum's single-pass liquid/frosted glass shader.
pub(crate) struct GlassPipeline {
    vs: ID3D11VertexShader,
    ps: ID3D11PixelShader,
    sampler: ID3D11SamplerState,
    cbuffer: ID3D11Buffer,
}

impl GlassPipeline {
    /// Compiles the vertex and glass pixel shaders and allocates the cbuffer and sampler.
    pub(crate) fn new(device: &ID3D11Device) -> Result<Self, CaptureError> {
        Ok(Self {
            vs: create_vertex_shader(device, FULLSCREEN_VS_HLSL, "vs_main")?,
            ps: create_pixel_shader(device, VITRUM_GLASS_PS_HLSL, "ps_glass")?,
            sampler: create_linear_clamp_sampler(device)?,
            cbuffer: create_constant_buffer::<GlassConstants>(device)?,
        })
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
            context.PSSetSamplers(0, Some(&[Some(self.sampler.clone())]));
            context
                .PSSetShaderResources(0, Some(&[Some(sharp_srv.clone()), Some(blur_srv.clone())]));
            context.Draw(3, 0);
            context.PSSetShaderResources(0, Some(&unbind));
        }
        Ok(())
    }
}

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
