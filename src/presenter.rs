//! Milestone 2 presenter: connects WGC monitor capture, the Dual-Kawase GPU blur pyramid,
//! and the lower-target DirectComposition swap chain into a live blurred backdrop.

use std::ffi::c_void;
use std::time::Duration;

use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Direct3D::D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_VIEWPORT, ID3D11Device, ID3D11DeviceContext, ID3D11PixelShader, ID3D11SamplerState,
    ID3D11ShaderResourceView, ID3D11VertexShader,
};
use windows::Win32::UI::WindowsAndMessaging::GetWindowRect;

use crate::blur::BlurPyramid;
use crate::dcomp::DirectCompPresenter;
use crate::shader::{
    FULLSCREEN_VS_HLSL, create_linear_clamp_sampler, create_pixel_shader, create_vertex_shader,
};
use crate::types::{
    CaptureConfig, CaptureError, CaptureMode, Hwnd, ScreenRect, crop_screen_rect_to_texture,
};
use crate::wgc::MonitorCapture;

const BLIT_PS_HLSL: &str = r#"
Texture2D    blurred_tex : register(t0);
SamplerState lin_smp     : register(s0);

struct PsIn {
    float4 pos : SV_Position;
    float2 uv  : TEXCOORD0;
};

float4 ps_blit(PsIn i) : SV_Target {
    float3 rgb = blurred_tex.Sample(lin_smp, i.uv).rgb;
    return float4(rgb, 1.0);
}
"#;

/// Computes normalized `[u0, v0, du, dv]` UV coordinates for `window_rect` inside `monitor_rect`
/// and texture dimensions `tex_size`. Returns `None` if there is no overlap.
#[must_use]
pub fn window_uv_rect(
    window_rect: ScreenRect,
    monitor_rect: ScreenRect,
    tex_size: (u32, u32),
) -> Option<[f32; 4]> {
    let region = crop_screen_rect_to_texture(window_rect, monitor_rect, tex_size.0, tex_size.1)?;
    let inv_w = 1.0 / tex_size.0 as f32;
    let inv_h = 1.0 / tex_size.1 as f32;
    Some([
        region.x as f32 * inv_w,
        region.y as f32 * inv_h,
        region.width as f32 * inv_w,
        region.height as f32 * inv_h,
    ])
}

/// Live blurred backdrop attached to a window's lower DirectComposition target.
pub struct BlurBackdrop {
    hwnd: Hwnd,
    capture: MonitorCapture,
    blur: BlurPyramid,
    dcomp: DirectCompPresenter,
    vs: ID3D11VertexShader,
    ps_blit: ID3D11PixelShader,
    sampler: ID3D11SamplerState,
}

impl BlurBackdrop {
    /// Attaches a blurred live backdrop behind `hwnd`.
    pub fn attach(hwnd: Hwnd, mut config: CaptureConfig) -> Result<Self, CaptureError> {
        if !config.excluded_windows.contains(&hwnd) {
            config.excluded_windows.push(hwnd);
        }
        let capture = MonitorCapture::start_for_window(Some(hwnd), config)?;
        let win_rect = query_window_rect(hwnd)?;
        let device = capture.device();
        let dcomp = DirectCompPresenter::new(device, hwnd, win_rect.width(), win_rect.height())?;
        let blur = BlurPyramid::new(device)?;
        let vs = create_vertex_shader(device, FULLSCREEN_VS_HLSL, "vs_main")?;
        let ps_blit = create_pixel_shader(device, BLIT_PS_HLSL, "ps_blit")?;
        let sampler = create_linear_clamp_sampler(device)?;

        Ok(Self {
            hwnd,
            capture,
            blur,
            dcomp,
            vs,
            ps_blit,
            sampler,
        })
    }

    /// Returns the active capture exclusion mode.
    #[must_use]
    pub fn mode(&self) -> CaptureMode {
        self.capture.mode()
    }

    /// Captures one frame, blurs the region behind the window, and presents it on the lower
    /// DirectComposition target.
    pub fn render_once(
        &mut self,
        timeout: Duration,
        blur_passes: usize,
        blur_offset: f32,
    ) -> Result<(), CaptureError> {
        let frame = self.capture.next_frame(timeout)?;
        let win_rect = query_window_rect(self.hwnd)?;
        let win_w = win_rect.width().max(1);
        let win_h = win_rect.height().max(1);

        let device = self.capture.device().clone();
        let context = self.capture.context().clone();
        self.dcomp.resize(&device, win_w, win_h)?;

        let uv_rect = window_uv_rect(
            win_rect,
            frame.monitor_rect(),
            (frame.width(), frame.height()),
        )
        .ok_or(CaptureError::EmptyRegion)?;

        let src_srv = create_srv(&device, frame.texture())?;
        let (blurred_srv, _tex, _dim) = self.blur.run(
            &device,
            &context,
            &src_srv,
            (frame.width(), frame.height()),
            uv_rect,
            self.dcomp.size(),
            blur_passes,
            blur_offset,
        )?;
        let blurred_srv = blurred_srv.clone();

        self.blit_to_backbuffer(&context, &blurred_srv)?;
        self.dcomp.present()
    }

    fn blit_to_backbuffer(
        &self,
        context: &ID3D11DeviceContext,
        src_srv: &ID3D11ShaderResourceView,
    ) -> Result<(), CaptureError> {
        let rtv = self.dcomp.backbuffer_rtv()?;
        let (w, h) = self.dcomp.size();
        let vp = D3D11_VIEWPORT {
            TopLeftX: 0.0,
            TopLeftY: 0.0,
            Width: w as f32,
            Height: h as f32,
            MinDepth: 0.0,
            MaxDepth: 1.0,
        };
        let unbind_srv: [Option<ID3D11ShaderResourceView>; 1] = [None];
        // SAFETY: All pipeline resources are live on the same D3D11 device.
        unsafe {
            context.IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            context.RSSetViewports(Some(&[vp]));
            context.OMSetRenderTargets(Some(&[Some(rtv.clone())]), None);
            context.VSSetShader(&self.vs, None);
            context.PSSetShader(&self.ps_blit, None);
            context.PSSetSamplers(0, Some(&[Some(self.sampler.clone())]));
            context.PSSetShaderResources(0, Some(&[Some(src_srv.clone())]));
            context.Draw(3, 0);
            context.PSSetShaderResources(0, Some(&unbind_srv));
        }
        Ok(())
    }
}

fn query_window_rect(hwnd: Hwnd) -> Result<ScreenRect, CaptureError> {
    let mut rc = RECT::default();
    // SAFETY: `hwnd` is the attached window handle.
    unsafe { GetWindowRect(HWND(hwnd.0 as *mut c_void), &mut rc) }
        .map_err(|e| CaptureError::win("GetWindowRect", e))?;
    Ok(ScreenRect {
        left: rc.left,
        top: rc.top,
        right: rc.right,
        bottom: rc.bottom,
    })
}

fn create_srv(
    device: &ID3D11Device,
    texture: &windows::Win32::Graphics::Direct3D11::ID3D11Texture2D,
) -> Result<ID3D11ShaderResourceView, CaptureError> {
    let mut srv = None;
    // SAFETY: `texture` is a captured BGRA8 frame texture with shader-resource bind support.
    unsafe { device.CreateShaderResourceView(texture, None, Some(&mut srv)) }
        .map_err(|e| CaptureError::win("CreateShaderResourceView(capture)", e))?;
    srv.ok_or(CaptureError::Unsupported("capture SRV null"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_uv_rect_maps_subrect_to_normalized_uvs() {
        let monitor = ScreenRect::from_xywh(0, 0, 2000, 1000);
        let window = ScreenRect::from_xywh(500, 250, 1000, 500);
        let uv = window_uv_rect(window, monitor, (2000, 1000)).expect("overlapping rect");
        assert!((uv[0] - 0.25).abs() < 1e-6);
        assert!((uv[1] - 0.25).abs() < 1e-6);
        assert!((uv[2] - 0.50).abs() < 1e-6);
        assert!((uv[3] - 0.50).abs() < 1e-6);
    }

    #[test]
    fn blit_pixel_shader_compiles_cleanly() {
        let bc = crate::shader::compile_hlsl(BLIT_PS_HLSL, "ps_blit", "ps_5_0")
            .expect("blit PS should compile");
        assert!(!bc.is_empty());
    }
}
