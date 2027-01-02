//! The renderer's calls for calm glass, the brightness grid and the watches.

use std::time::Instant;

use windows::Win32::Graphics::Direct3D::D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE, D3D11_TEXTURE2D_DESC,
    D3D11_USAGE_DEFAULT, D3D11_VIEWPORT, ID3D11Buffer, ID3D11Device, ID3D11DeviceContext,
    ID3D11PixelShader, ID3D11RenderTargetView, ID3D11SamplerState, ID3D11ShaderResourceView,
    ID3D11VertexShader,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_R16G16B16A16_UNORM, DXGI_SAMPLE_DESC};

use super::{Capture, GlassRenderer, behind_window};
use crate::backdrop_feed::{CalmGpu, CalmState};
use crate::backdrop_grid::BackdropGrid;
use crate::calm::CalmParams;
use crate::sensor::{BackdropEvent, Watch, WatchId};
use crate::shader::{
    FULLSCREEN_VS_HLSL, create_constant_buffer, create_linear_clamp_sampler, create_pixel_shader,
    create_vertex_shader, update_constant_buffer,
};
use crate::types::{CaptureError, ScreenRect, crop_screen_rect_to_texture};
use crate::wgc::CapturedFrame;

const STILL_PART_HLSL: &str = r#"
cbuffer Part : register(b0) {
    float4 uv_rect; // xy = min uv, zw = uv size
};

Texture2D    picture : register(t0);
SamplerState lin_smp : register(s0);

float4 ps_part(float4 position : SV_Position, float2 uv : TEXCOORD0) : SV_Target {
    return picture.Sample(lin_smp, uv_rect.xy + uv * uv_rect.zw);
}
"#;

/// The window's part of a picture or texture, as large as the window: what calm glass without
/// blur follows.
// shortcut: one linear sample per pixel, while live glass samples bicubic, so hard edges of a
// scaled picture differ; draw it with the glass's own filter if that shows.
pub(super) struct StillPart {
    vs: ID3D11VertexShader,
    ps: ID3D11PixelShader,
    sampler: ID3D11SamplerState,
    cbuffer: ID3D11Buffer,
    target: Option<((u32, u32), ID3D11RenderTargetView, ID3D11ShaderResourceView)>,
}

impl StillPart {
    fn new(device: &ID3D11Device) -> Result<Self, CaptureError> {
        Ok(Self {
            vs: create_vertex_shader(device, FULLSCREEN_VS_HLSL, "vs_main")?,
            ps: create_pixel_shader(device, STILL_PART_HLSL, "ps_part")?,
            sampler: create_linear_clamp_sampler(device)?,
            cbuffer: create_constant_buffer::<[f32; 4]>(device)?,
            target: None,
        })
    }

    /// Draws the part of `picture` at `uv_rect` into a picture of `size` and returns it.
    fn draw(
        &mut self,
        device: &ID3D11Device,
        context: &ID3D11DeviceContext,
        picture: &ID3D11ShaderResourceView,
        uv_rect: [f32; 4],
        size: (u32, u32),
    ) -> Result<ID3D11ShaderResourceView, CaptureError> {
        if self.target.as_ref().is_none_or(|(held, ..)| *held != size) {
            self.target = Some(target(device, size)?);
        }
        let Some((_, rtv, srv)) = &self.target else {
            return Err(CaptureError::Unsupported("calm part missing"));
        };
        update_constant_buffer(context, &self.cbuffer, &uv_rect)?;
        let viewport = D3D11_VIEWPORT {
            Width: size.0 as f32,
            Height: size.1 as f32,
            MaxDepth: 1.0,
            ..Default::default()
        };
        // SAFETY: all are live objects of this device, the target is not the picture, and
        // both are unbound right after the draw.
        unsafe {
            context.IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            context.VSSetShader(&self.vs, None);
            context.PSSetShader(&self.ps, None);
            context.PSSetSamplers(0, Some(&[Some(self.sampler.clone())]));
            context.PSSetConstantBuffers(0, Some(&[Some(self.cbuffer.clone())]));
            context.RSSetViewports(Some(&[viewport]));
            context.OMSetRenderTargets(Some(&[Some(rtv.clone())]), None);
            context.PSSetShaderResources(0, Some(&[Some(picture.clone())]));
            context.Draw(3, 0);
            context.PSSetShaderResources(0, Some(&[None]));
            context.OMSetRenderTargets(None, None);
        }
        Ok(srv.clone())
    }
}

/// A render target of `size` in the calm history's format, and its view.
fn target(
    device: &ID3D11Device,
    size: (u32, u32),
) -> Result<((u32, u32), ID3D11RenderTargetView, ID3D11ShaderResourceView), CaptureError> {
    let desc = D3D11_TEXTURE2D_DESC {
        Width: size.0,
        Height: size.1,
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_R16G16B16A16_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Usage: D3D11_USAGE_DEFAULT,
        BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32,
        CPUAccessFlags: 0,
        MiscFlags: 0,
    };
    let (mut texture, mut rtv, mut srv) = (None, None, None);
    // SAFETY: `desc` is a valid render target and shader resource, and so are the views of it.
    unsafe {
        device
            .CreateTexture2D(&desc, None, Some(&mut texture))
            .map_err(|e| CaptureError::win("CreateTexture2D(calm still part)", e))?;
        let texture = texture.ok_or(CaptureError::Unsupported("calm part null"))?;
        device
            .CreateRenderTargetView(&texture, None, Some(&mut rtv))
            .map_err(|e| CaptureError::win("CreateRenderTargetView(calm still part)", e))?;
        device
            .CreateShaderResourceView(&texture, None, Some(&mut srv))
            .map_err(|e| CaptureError::win("CreateShaderResourceView(calm still part)", e))?;
    }
    let rtv = rtv.ok_or(CaptureError::Unsupported("calm part RTV null"))?;
    let srv = srv.ok_or(CaptureError::Unsupported("calm part SRV null"))?;
    Ok((size, rtv, srv))
}

impl CalmState {
    /// Moves the history towards what lies behind `window` and returns it.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn picture(
        &mut self,
        gpu: &mut Option<CalmGpu>,
        still_part: &mut Option<StillPart>,
        capture: &Capture,
        frame: &CapturedFrame,
        window: ScreenRect,
        sharp: &ID3D11ShaderResourceView,
        blurred: ID3D11ShaderResourceView,
        blur_size: Option<(u32, u32)>,
        uv_rect: [f32; 4],
        blur: (usize, f32),
        now: Instant,
        settling: bool,
    ) -> Result<ID3D11ShaderResourceView, CaptureError> {
        let (device, context) = (capture.device(), capture.context());
        let calm = match gpu {
            Some(calm) => calm,
            none => none.insert(CalmGpu::new(device)?),
        };
        let size = (frame.width(), frame.height());
        let place = match capture {
            Capture::Monitor(_) => (window, frame.monitor_rect(), size, blur_size.is_some()),
            // A new picture may differ in size and area: calm follows it, so neither counts.
            Capture::Still(_) => (window, window, (0, 0), blur_size.is_some()),
        };
        // Another amount of blur is another picture to follow, also on a still backdrop.
        if std::mem::replace(&mut self.blur, blur) != blur {
            calm.pass.note_new_backdrop();
        }
        if self.moved(place) {
            calm.pass.reset();
        }
        let (current, size) = match (blur_size, capture) {
            (Some(size), _) => (blurred, size),
            // A picture's texels are not screen pixels, so its part is sampled, not copied.
            (None, Capture::Still(_)) => {
                let part = match still_part {
                    Some(part) => part,
                    none => none.insert(StillPart::new(device)?),
                };
                let size = (window.width().max(1), window.height().max(1));
                (part.draw(device, context, sharp, uv_rect, size)?, size)
            }
            (None, Capture::Monitor(_)) => {
                let monitor = frame.monitor_rect();
                let part = crop_screen_rect_to_texture(window, monitor, size.0, size.1)
                    .ok_or(CaptureError::EmptyRegion)?;
                calm.copy_part(device, context, frame.texture(), part)?
            }
        };
        let dt = self.dt(now, settling);
        let picture = calm
            .pass
            .run(device, context, &current, size, self.params, dt)?;
        #[cfg(test)]
        {
            calm.shown = Some(picture.clone());
        }
        Ok(picture)
    }
}

impl GlassRenderer {
    /// Takes in late answers of the graphics card, also in ticks without a new frame. A change
    /// found behind the window is drawn in this tick. Returns `true` if the watches are to note
    /// the last frame.
    pub(super) fn late_answers(&mut self, window: ScreenRect, now: Instant) -> bool {
        // Only captured frames are compared.
        let (Capture::Monitor(_), Some(frame)) = (&self.capture, &self.last_frame) else {
            return false;
        };
        let (device, context) = (self.capture.device(), self.capture.context());
        let (monitor, size) = (frame.monitor_rect(), (frame.width(), frame.height()));
        let pixels = (device, context, frame.texture());
        let behind = behind_window(window, monitor, size);
        let redraw = self
            .same_pixels
            .as_mut()
            .zip(behind)
            .is_some_and(|(same, r)| same.answered(context, frame.texture(), r, now));
        let calm = self.calm.answered(now, window, monitor, size, pixels);
        if (redraw || calm)
            && let Some(gpu) = &mut self.calm_gpu
        {
            gpu.pass.note_new_backdrop();
        }
        self.dirty |= redraw || calm;
        self.grid.answered(now, window, monitor, size, pixels);
        self.watches.answered(context, now)
    }

    /// Lets the glass follow its backdrop slowly, or hold it.
    pub fn set_calm(&mut self, calm: CalmParams) {
        if self.calm.set(calm) {
            if !calm.is_on() {
                self.calm_gpu = None;
                self.still_part = None;
            }
            self.dirty = true;
        }
    }

    /// Turns the brightness grid of what lies behind the window on or off; off by
    /// default. [`Self::render_frame`] reads it after a change or a move, at most every
    /// 100 ms. After a failed read it stays off.
    pub fn set_grid(&mut self, on: bool) {
        self.grid.set(on);
    }

    /// The newest grid not taken yet; never waits.
    pub fn take_grid(&mut self) -> Option<BackdropGrid> {
        self.grid.poll(self.capture.context());
        self.grid.take()
    }

    /// Adds, replaces or (with `None`) removes a watch on what lies behind the
    /// window. Returns `false` if it is one too many.
    pub fn set_watch(&mut self, id: WatchId, watch: Option<Watch>) -> bool {
        self.watches.state.set(id, watch, Instant::now())
    }

    /// The watch events due now; `Still` needs no new frame.
    pub fn take_backdrop_events(&mut self) -> Vec<BackdropEvent> {
        self.watches.poll(Instant::now())
    }

    /// To call when the window stops being drawn: the watches report nothing until
    /// the next [`Self::render_frame`], which counts as a change everywhere.
    pub fn pause_watches(&mut self) {
        self.watches.pause();
    }
}

#[cfg(test)]
#[path = "tests/selfcheck_calm_still_part.rs"]
mod selfcheck_calm_still_part;
