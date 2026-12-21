//! 5-level Dual-Kawase GPU blur pyramid for smooth, artifact-free frosted glass.

use windows::Win32::Graphics::Direct3D::D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE, D3D11_TEXTURE2D_DESC,
    D3D11_USAGE_DEFAULT, D3D11_VIEWPORT, ID3D11Buffer, ID3D11Device, ID3D11DeviceContext,
    ID3D11PixelShader, ID3D11RenderTargetView, ID3D11SamplerState, ID3D11ShaderResourceView,
    ID3D11Texture2D, ID3D11VertexShader,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};

use crate::shader::{
    FULLSCREEN_VS_HLSL, create_constant_buffer, create_linear_clamp_sampler, create_pixel_shader,
    create_vertex_shader, update_constant_buffer,
};
use crate::types::CaptureError;

/// Maximum number of downsample/upsample pyramid levels (1/2 .. 1/32).
pub const MAX_BLUR_LEVELS: usize = 5;

const KAWASE_HLSL: &str = r#"
cbuffer BlurParams : register(b0) {
    float4 uv_rect;    // xy = min uv, zw = uv size
    float2 texel_size; // 1.0 / src_w, 1.0 / src_h
    float  offset;
    float  _pad;
};

Texture2D    src_tex : register(t0);
SamplerState lin_smp : register(s0);

struct PsIn {
    float4 pos : SV_Position;
    float2 uv  : TEXCOORD0;
};

float2 map_uv(float2 uv) {
    return uv_rect.xy + uv * uv_rect.zw;
}

float4 ps_down(PsIn i) : SV_Target {
    float2 uv = map_uv(i.uv);
    float2 hp = texel_size * (0.5 + offset);
    float2 lo = uv_rect.xy + texel_size * 0.5;
    float2 hi = uv_rect.xy + uv_rect.zw - texel_size * 0.5;

    float4 sum = src_tex.Sample(lin_smp, clamp(uv, lo, hi)) * 4.0;
    sum += src_tex.Sample(lin_smp, clamp(uv + float2(-hp.x, -hp.y), lo, hi));
    sum += src_tex.Sample(lin_smp, clamp(uv + float2( hp.x, -hp.y), lo, hi));
    sum += src_tex.Sample(lin_smp, clamp(uv + float2(-hp.x,  hp.y), lo, hi));
    sum += src_tex.Sample(lin_smp, clamp(uv + float2( hp.x,  hp.y), lo, hi));
    return sum * 0.125;
}

float4 ps_up(PsIn i) : SV_Target {
    float2 uv = i.uv;
    float2 hp = texel_size * (0.5 + offset);

    float4 sum = src_tex.Sample(lin_smp, uv + float2(-hp.x * 2.0, 0.0));
    sum += src_tex.Sample(lin_smp, uv + float2(-hp.x,  hp.y)) * 2.0;
    sum += src_tex.Sample(lin_smp, uv + float2( 0.0,   hp.y * 2.0));
    sum += src_tex.Sample(lin_smp, uv + float2( hp.x,  hp.y)) * 2.0;
    sum += src_tex.Sample(lin_smp, uv + float2( hp.x * 2.0, 0.0));
    sum += src_tex.Sample(lin_smp, uv + float2( hp.x, -hp.y)) * 2.0;
    sum += src_tex.Sample(lin_smp, uv + float2( 0.0,  -hp.y * 2.0));
    sum += src_tex.Sample(lin_smp, uv + float2(-hp.x, -hp.y)) * 2.0;
    return sum / 12.0;
}
"#;

#[repr(C)]
#[derive(Clone, Copy)]
struct BlurParams {
    uv_rect: [f32; 4],
    texel_size: [f32; 2],
    offset: f32,
    _pad: f32,
}

const _: () = assert!(std::mem::size_of::<BlurParams>() == 32);

struct MipLevel {
    width: u32,
    height: u32,
    texture: ID3D11Texture2D,
    rtv: ID3D11RenderTargetView,
    srv: ID3D11ShaderResourceView,
}

impl MipLevel {
    fn new(device: &ID3D11Device, width: u32, height: u32) -> Result<Self, CaptureError> {
        let width = width.max(1);
        let height = height.max(1);
        let desc = D3D11_TEXTURE2D_DESC {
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
            BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32,
            CPUAccessFlags: 0,
            MiscFlags: 0,
        };
        let mut texture = None;
        // SAFETY: `desc` is a valid BGRA8 render-target + shader-resource texture descriptor.
        unsafe { device.CreateTexture2D(&desc, None, Some(&mut texture)) }
            .map_err(|e| CaptureError::win("CreateTexture2D(blur mip)", e))?;
        let texture = texture.ok_or(CaptureError::Unsupported("blur mip texture null"))?;

        let mut rtv = None;
        // SAFETY: `texture` has `D3D11_BIND_RENDER_TARGET`.
        unsafe { device.CreateRenderTargetView(&texture, None, Some(&mut rtv)) }
            .map_err(|e| CaptureError::win("CreateRenderTargetView(blur mip)", e))?;
        let rtv = rtv.ok_or(CaptureError::Unsupported("blur mip RTV null"))?;

        let mut srv = None;
        // SAFETY: `texture` has `D3D11_BIND_SHADER_RESOURCE`.
        unsafe { device.CreateShaderResourceView(&texture, None, Some(&mut srv)) }
            .map_err(|e| CaptureError::win("CreateShaderResourceView(blur mip)", e))?;
        let srv = srv.ok_or(CaptureError::Unsupported("blur mip SRV null"))?;

        Ok(Self {
            width,
            height,
            texture,
            rtv,
            srv,
        })
    }
}

/// Computes the half-resolution mip chain dimensions for `base_w x base_h`.
#[must_use]
pub fn compute_mip_dimensions(base_w: u32, base_h: u32, levels: usize) -> Vec<(u32, u32)> {
    let count = levels.clamp(1, MAX_BLUR_LEVELS);
    let mut dims = Vec::with_capacity(count);
    let mut w = base_w.max(1);
    let mut h = base_h.max(1);
    for _ in 0..count {
        w = (w / 2).max(1);
        h = (h / 2).max(1);
        dims.push((w, h));
    }
    dims
}

/// Reusable GPU Dual-Kawase blur pyramid.
pub(crate) struct BlurPyramid {
    vs: ID3D11VertexShader,
    ps_down: ID3D11PixelShader,
    ps_up: ID3D11PixelShader,
    sampler: ID3D11SamplerState,
    cbuffer: ID3D11Buffer,
    base_size: (u32, u32),
    levels: Vec<MipLevel>,
    last_depth: usize,
}

impl BlurPyramid {
    /// Compiles the Dual-Kawase shaders and allocates pipeline state on `device`.
    pub(crate) fn new(device: &ID3D11Device) -> Result<Self, CaptureError> {
        Ok(Self {
            vs: create_vertex_shader(device, FULLSCREEN_VS_HLSL, "vs_main")?,
            ps_down: create_pixel_shader(device, KAWASE_HLSL, "ps_down")?,
            ps_up: create_pixel_shader(device, KAWASE_HLSL, "ps_up")?,
            sampler: create_linear_clamp_sampler(device)?,
            cbuffer: create_constant_buffer::<BlurParams>(device)?,
            base_size: (0, 0),
            levels: Vec::new(),
            last_depth: 0,
        })
    }

    /// Ensures the mip pyramid matches `target_w x target_h`.
    fn ensure_levels(
        &mut self,
        device: &ID3D11Device,
        target_w: u32,
        target_h: u32,
    ) -> Result<(), CaptureError> {
        let size = (target_w.max(1), target_h.max(1));
        if self.base_size == size && self.levels.len() == MAX_BLUR_LEVELS {
            return Ok(());
        }
        let dims = compute_mip_dimensions(size.0, size.1, MAX_BLUR_LEVELS);
        let mut levels = Vec::with_capacity(dims.len());
        for (w, h) in dims {
            levels.push(MipLevel::new(device, w, h)?);
        }
        self.base_size = size;
        self.levels = levels;
        self.last_depth = 0;
        Ok(())
    }

    /// Runs `passes` (clamped to `1..=MAX_BLUR_LEVELS`) of Dual-Kawase downsample + upsample
    /// from `src_srv` (cropped by normalized `src_uv_rect = [u0, v0, du, dv]`) and returns
    /// the blurred half-res SRV and texture.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn run(
        &mut self,
        device: &ID3D11Device,
        context: &ID3D11DeviceContext,
        src_srv: &ID3D11ShaderResourceView,
        src_size: (u32, u32),
        src_uv_rect: [f32; 4],
        target_size: (u32, u32),
        passes: usize,
        offset: f32,
    ) -> Result<(&ID3D11ShaderResourceView, &ID3D11Texture2D, (u32, u32)), CaptureError> {
        self.ensure_levels(device, target_size.0, target_size.1)?;
        let depth = passes.clamp(1, self.levels.len());
        let offset = sanitize_blur_offset(offset);

        // SAFETY: Setting pipeline shaders, sampler, cbuffer, and triangle-list topology.
        unsafe {
            context.IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            context.VSSetShader(&self.vs, None);
            context.PSSetSamplers(0, Some(&[Some(self.sampler.clone())]));
            context.PSSetConstantBuffers(0, Some(&[Some(self.cbuffer.clone())]));
        }

        // Downsample chain: src -> level[0] -> ... -> level[depth - 1]
        for i in 0..depth {
            let (in_w, in_h, uv_rect, in_srv) = if i == 0 {
                (src_size.0.max(1), src_size.1.max(1), src_uv_rect, src_srv)
            } else {
                let prev = &self.levels[i - 1];
                (prev.width, prev.height, [0.0, 0.0, 1.0, 1.0], &prev.srv)
            };

            let params = BlurParams {
                uv_rect,
                texel_size: [1.0 / in_w as f32, 1.0 / in_h as f32],
                offset,
                _pad: 0.0,
            };
            update_constant_buffer(context, &self.cbuffer, &params)?;
            draw_pass(context, &self.ps_down, in_srv, &self.levels[i]);
        }

        // Upsample chain: level[depth - 1] -> ... -> level[0]
        for i in (1..depth).rev() {
            let src = &self.levels[i];
            let dst = &self.levels[i - 1];
            let params = BlurParams {
                uv_rect: [0.0, 0.0, 1.0, 1.0],
                texel_size: [1.0 / src.width as f32, 1.0 / src.height as f32],
                offset,
                _pad: 0.0,
            };
            update_constant_buffer(context, &self.cbuffer, &params)?;
            draw_pass(context, &self.ps_up, &src.srv, dst);
        }

        self.last_depth = depth;
        let top = &self.levels[0];
        Ok((&top.srv, &top.texture, (top.width, top.height)))
    }

    /// Returns the smallest (deepest) mip texture and its dimensions for ultra-cheap
    /// backdrop luminance/dominant-color readback.
    pub(crate) fn clear_last_depth(&mut self) {
        self.last_depth = 0;
    }

    pub(crate) fn smallest_mip(&self) -> Option<(&ID3D11Texture2D, (u32, u32))> {
        self.levels
            .get(self.last_depth.checked_sub(1)?)
            .map(|l| (&l.texture, (l.width, l.height)))
    }
}

fn sanitize_blur_offset(offset: f32) -> f32 {
    if offset.is_finite() {
        offset.clamp(0.0, 4.0)
    } else {
        0.0
    }
}

fn draw_pass(
    context: &ID3D11DeviceContext,
    ps: &ID3D11PixelShader,
    src_srv: &ID3D11ShaderResourceView,
    dst: &MipLevel,
) {
    let vp = D3D11_VIEWPORT {
        TopLeftX: 0.0,
        TopLeftY: 0.0,
        Width: dst.width as f32,
        Height: dst.height as f32,
        MinDepth: 0.0,
        MaxDepth: 1.0,
    };
    let unbind_srv: [Option<ID3D11ShaderResourceView>; 1] = [None];
    // SAFETY: `dst.rtv` and `src_srv` are distinct live views on this D3D11 device; we unbind
    // SRV slot 0 immediately after drawing so the next pass never hazards on RTV/SRV aliasing.
    unsafe {
        context.RSSetViewports(Some(&[vp]));
        context.OMSetRenderTargets(Some(&[Some(dst.rtv.clone())]), None);
        context.PSSetShader(ps, None);
        context.PSSetShaderResources(0, Some(&[Some(src_srv.clone())]));
        context.Draw(3, 0);
        context.PSSetShaderResources(0, Some(&unbind_srv));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::d3d::D3dContext;
    use crate::types::TextureRegion;
    use windows::Win32::Graphics::Direct3D11::D3D11_SUBRESOURCE_DATA;

    #[test]
    fn sanitize_blur_offset_maps_non_finite_to_zero_and_clamps_range() {
        assert_eq!(sanitize_blur_offset(f32::NAN), 0.0);
        assert_eq!(sanitize_blur_offset(f32::INFINITY), 0.0);
        assert_eq!(sanitize_blur_offset(f32::NEG_INFINITY), 0.0);
        assert_eq!(sanitize_blur_offset(-2.0), 0.0);
        assert_eq!(sanitize_blur_offset(1.5), 1.5);
        assert_eq!(sanitize_blur_offset(9.0), 4.0);
    }

    #[test]
    fn smallest_mip_is_none_before_first_run() {
        let ctx = D3dContext::new().expect("D3D11 device");
        let pyramid = BlurPyramid::new(&ctx.device).expect("pyramid");
        assert!(pyramid.smallest_mip().is_none());
    }

    #[test]
    fn compute_mip_dimensions_halves_and_clamps_to_one() {
        assert_eq!(
            compute_mip_dimensions(1920, 1080, 5),
            vec![(960, 540), (480, 270), (240, 135), (120, 67), (60, 33)]
        );
        assert_eq!(
            compute_mip_dimensions(4, 2, 5),
            vec![(2, 1), (1, 1), (1, 1), (1, 1), (1, 1)]
        );
    }

    #[test]
    fn blur_pyramid_softens_sharp_red_green_boundary_on_gpu() {
        let ctx = D3dContext::new().expect("D3D11 device");
        let w = 64u32;
        let h = 64u32;
        let mut pixels: Vec<u8> = Vec::with_capacity((w * h * 4) as usize);
        for _y in 0..h {
            for x in 0..w {
                if x < w / 2 {
                    pixels.extend_from_slice(&[0u8, 0, 255, 255]); // BGRA red
                } else {
                    pixels.extend_from_slice(&[0u8, 255, 0, 255]); // BGRA green
                }
            }
        }

        let desc = D3D11_TEXTURE2D_DESC {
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
        // SAFETY: `pixels` holds `w * h * 4` BGRA bytes matching `desc` and `init`.
        unsafe {
            ctx.device
                .CreateTexture2D(&desc, Some(&init), Some(&mut src_tex))
        }
        .expect("create source texture");
        let src_tex = src_tex.expect("non-null source texture");

        let mut src_srv = None;
        // SAFETY: `src_tex` has `D3D11_BIND_SHADER_RESOURCE`.
        unsafe {
            ctx.device
                .CreateShaderResourceView(&src_tex, None, Some(&mut src_srv))
        }
        .expect("create source SRV");
        let src_srv = src_srv.expect("non-null source SRV");

        let mut pyramid = BlurPyramid::new(&ctx.device).expect("create blur pyramid");
        let (_srv, out_tex, (ow, oh)) = pyramid
            .run(
                &ctx.device,
                &ctx.context,
                &src_srv,
                (w, h),
                [0.0, 0.0, 1.0, 1.0],
                (w, h),
                3,
                1.0,
            )
            .expect("run blur pyramid");
        assert_eq!((ow, oh), (32, 32));

        let out_bgra = ctx
            .readback_region_bgra(
                out_tex,
                TextureRegion {
                    x: 0,
                    y: 0,
                    width: ow,
                    height: oh,
                },
            )
            .expect("readback blurred output");

        // Center pixel right on the split (x = ow/2, y = oh/2) must blend both red and green!
        let row = (oh / 2) as usize;
        let center_idx = (row * ow as usize + (ow / 2) as usize) * 4;
        let center_g = out_bgra[center_idx + 1];
        let center_r = out_bgra[center_idx + 2];
        let center_b = out_bgra[center_idx];
        let center_a = out_bgra[center_idx + 3];
        assert!(
            center_r > 60 && center_g > 60,
            "expected blended center pixel, got RGBA=({center_r},{center_g},{center_b},{center_a}), first4={:?}",
            &out_bgra[..16]
        );

        // Far-left pixel stays predominantly red; far-right stays predominantly green.
        let left_idx = (row * ow as usize) * 4;
        assert!(out_bgra[left_idx + 2] > 200 && out_bgra[left_idx + 1] < 40);
        let right_idx = (row * ow as usize + (ow - 1) as usize) * 4;
        assert!(out_bgra[right_idx + 1] > 200 && out_bgra[right_idx + 2] < 40);
    }
    #[test]
    fn blur_pyramid_sanitizes_non_finite_offset() {
        let ctx = D3dContext::new().expect("D3D11 device");
        let w = 64u32;
        let h = 64u32;
        let mut pixels: Vec<u8> = Vec::with_capacity((w * h * 4) as usize);
        for _y in 0..h {
            for x in 0..w {
                if x < w / 2 {
                    pixels.extend_from_slice(&[0u8, 0, 255, 255]); // BGRA red
                } else {
                    pixels.extend_from_slice(&[0u8, 255, 0, 255]); // BGRA green
                }
            }
        }

        let desc = D3D11_TEXTURE2D_DESC {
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
        // SAFETY: `pixels` holds `w * h * 4` BGRA bytes matching `desc` and `init`.
        unsafe {
            ctx.device
                .CreateTexture2D(&desc, Some(&init), Some(&mut src_tex))
        }
        .expect("create source texture");
        let src_tex = src_tex.expect("non-null source texture");

        let mut src_srv = None;
        // SAFETY: `src_tex` has `D3D11_BIND_SHADER_RESOURCE`.
        unsafe {
            ctx.device
                .CreateShaderResourceView(&src_tex, None, Some(&mut src_srv))
        }
        .expect("create source SRV");
        let src_srv = src_srv.expect("non-null source SRV");

        let mut pyramid = BlurPyramid::new(&ctx.device).expect("create blur pyramid");
        for bad_offset in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let (_srv, out_tex, (ow, oh)) = pyramid
                .run(
                    &ctx.device,
                    &ctx.context,
                    &src_srv,
                    (w, h),
                    [0.0, 0.0, 1.0, 1.0],
                    (w, h),
                    2,
                    bad_offset,
                )
                .expect("run blur pyramid with non-finite offset");
            let out_bgra = ctx
                .readback_region_bgra(
                    out_tex,
                    TextureRegion {
                        x: 0,
                        y: 0,
                        width: ow,
                        height: oh,
                    },
                )
                .expect("readback blurred output");
            let row = (oh / 2) as usize;
            let right_idx = (row * ow as usize + (ow - 1) as usize) * 4;
            let right_g = out_bgra[right_idx + 1];
            let right_r = out_bgra[right_idx + 2];
            assert!(
                right_g > 200 && right_r < 40,
                "non-finite offset {bad_offset} corrupted right-side green pixel to RGB=({right_r},{right_g},{})",
                out_bgra[right_idx]
            );
        }
    }
    #[test]
    fn smallest_mip_returns_populated_level_for_every_pass_count() {
        let ctx = D3dContext::new().expect("D3D11 device");
        let w = 64u32;
        let h = 64u32;
        let pixels = vec![220u8; (w * h * 4) as usize];

        let desc = D3D11_TEXTURE2D_DESC {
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
        // SAFETY: `pixels` holds `w * h * 4` BGRA bytes matching `desc` and `init`.
        unsafe {
            ctx.device
                .CreateTexture2D(&desc, Some(&init), Some(&mut src_tex))
        }
        .expect("create source texture");
        let src_tex = src_tex.expect("non-null source texture");

        let mut src_srv = None;
        // SAFETY: `src_tex` has `D3D11_BIND_SHADER_RESOURCE`.
        unsafe {
            ctx.device
                .CreateShaderResourceView(&src_tex, None, Some(&mut src_srv))
        }
        .expect("create source SRV");
        let src_srv = src_srv.expect("non-null source SRV");

        for passes in 1..=MAX_BLUR_LEVELS {
            let mut pyramid = BlurPyramid::new(&ctx.device).expect("create blur pyramid");
            let _ = pyramid
                .run(
                    &ctx.device,
                    &ctx.context,
                    &src_srv,
                    (w, h),
                    [0.0, 0.0, 1.0, 1.0],
                    (w, h),
                    passes,
                    1.0,
                )
                .expect("run blur pyramid");

            let (mip_tex, (mw, mh)) = pyramid
                .smallest_mip()
                .expect("smallest_mip must be Some after run()");
            let out = ctx
                .readback_region_bgra(
                    mip_tex,
                    TextureRegion {
                        x: 0,
                        y: 0,
                        width: mw.min(4),
                        height: mh.min(4),
                    },
                )
                .expect("readback smallest mip");
            assert!(
                out[0] > 180 && out[1] > 180 && out[2] > 180,
                "passes={passes}: smallest_mip() returned unwritten/corrupt mip {:?} (dim={}x{})",
                &out[..4],
                mw,
                mh
            );
        }
    }
}
