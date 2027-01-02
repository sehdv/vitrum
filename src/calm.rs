//! Calm glass: a history picture that follows the backdrop slowly.

use windows::Win32::Graphics::Direct3D::D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE, D3D11_TEXTURE2D_DESC,
    D3D11_USAGE_DEFAULT, D3D11_VIEWPORT, ID3D11Buffer, ID3D11Device, ID3D11DeviceContext,
    ID3D11PixelShader, ID3D11RenderTargetView, ID3D11ShaderResourceView, ID3D11VertexShader,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_R16G16B16A16_UNORM, DXGI_SAMPLE_DESC};

use crate::shader::{
    FULLSCREEN_VS_HLSL, create_constant_buffer, create_pixel_shader, create_vertex_shader,
    update_constant_buffer,
};
use crate::types::CaptureError;

const CALM_HLSL: &str = r#"
Texture2D old_picture : register(t0);
Texture2D current_picture : register(t1);

cbuffer Calm : register(b0) {
    float alpha;
};

float4 ps_calm(float4 position : SV_Position) : SV_Target {
    int3 texel = int3(position.xy, 0);
    float4 current = current_picture.Load(texel);
    // A copy must not depend on the old picture, not even by rounding.
    if (alpha >= 1.0) {
        return current;
    }
    return lerp(old_picture.Load(texel), current, alpha);
}
"#;

/// The smallest part of the way one draw goes. Smaller steps round to nothing in 16 bit, so
/// their time is added up first.
const MIN_ALPHA: f32 = 1.0 / 256.0;
/// Settled when less than this part of the way is left.
const REST: f32 = 1.0 / 512.0;
const MAX_SECONDS: f32 = 30.0;
const MAX_DT: f32 = 1.0;

/// How calm the glass is: how slowly it follows its backdrop.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CalmParams {
    /// Time constant of the following, 0 (off) to 30.
    pub seconds: f32,
    /// Keeps the picture as it is.
    pub hold: bool,
}

impl CalmParams {
    /// Whether these params change what is drawn.
    #[must_use]
    pub fn is_on(self) -> bool {
        self.hold || self.limited_seconds() > 0.0
    }

    fn limited_seconds(self) -> f32 {
        limited(self.seconds, MAX_SECONDS)
    }
}

/// From 0 to `most`; NaN counts as 0, which `clamp` would keep.
fn limited(value: f32, most: f32) -> f32 {
    if value > 0.0 { value.min(most) } else { 0.0 }
}

#[repr(C)]
#[derive(Clone, Copy)]
struct CalmConstants {
    alpha: f32,
    _pad: [f32; 3],
}

struct Target {
    rtv: ID3D11RenderTargetView,
    srv: ID3D11ShaderResourceView,
}

impl Target {
    fn new(device: &ID3D11Device, (width, height): (u32, u32)) -> Result<Self, CaptureError> {
        let desc = D3D11_TEXTURE2D_DESC {
            Width: width,
            Height: height,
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
        let mut texture = None;
        // SAFETY: `desc` is a valid render-target + shader-resource texture descriptor.
        unsafe { device.CreateTexture2D(&desc, None, Some(&mut texture)) }
            .map_err(|e| CaptureError::win("CreateTexture2D(calm)", e))?;
        let texture = texture.ok_or(CaptureError::Unsupported("calm texture null"))?;

        let mut rtv = None;
        // SAFETY: `texture` has `D3D11_BIND_RENDER_TARGET`.
        unsafe { device.CreateRenderTargetView(&texture, None, Some(&mut rtv)) }
            .map_err(|e| CaptureError::win("CreateRenderTargetView(calm)", e))?;
        let rtv = rtv.ok_or(CaptureError::Unsupported("calm RTV null"))?;

        let mut srv = None;
        // SAFETY: `texture` has `D3D11_BIND_SHADER_RESOURCE`.
        unsafe { device.CreateShaderResourceView(&texture, None, Some(&mut srv)) }
            .map_err(|e| CaptureError::win("CreateShaderResourceView(calm)", e))?;
        let srv = srv.ok_or(CaptureError::Unsupported("calm SRV null"))?;

        Ok(Self { rtv, srv })
    }
}

/// The history picture: two textures used in turn.
pub(crate) struct CalmPass {
    vs: ID3D11VertexShader,
    ps: ID3D11PixelShader,
    cbuffer: ID3D11Buffer,
    size: (u32, u32),
    targets: Option<[Target; 2]>,
    latest: usize,
    /// Whether `targets[latest]` holds a picture.
    filled: bool,
    held: bool,
    settling: bool,
    /// Time since the last new backdrop.
    elapsed: f32,
    /// Time not drawn yet, in units of `seconds`.
    pending: f32,
}

impl CalmPass {
    pub(crate) fn new(device: &ID3D11Device) -> Result<Self, CaptureError> {
        Ok(Self {
            vs: create_vertex_shader(device, FULLSCREEN_VS_HLSL, "vs_main")?,
            ps: create_pixel_shader(device, CALM_HLSL, "ps_calm")?,
            cbuffer: create_constant_buffer::<CalmConstants>(device)?,
            size: (0, 0),
            targets: None,
            latest: 0,
            filled: false,
            held: false,
            settling: false,
            elapsed: 0.0,
            pending: 0.0,
        })
    }

    /// Moves the history towards `current`, a picture of `size`, by `dt` seconds and returns it.
    pub(crate) fn run(
        &mut self,
        device: &ID3D11Device,
        context: &ID3D11DeviceContext,
        current: &ID3D11ShaderResourceView,
        size: (u32, u32),
        params: CalmParams,
        dt: f32,
    ) -> Result<ID3D11ShaderResourceView, CaptureError> {
        let size = (size.0.max(1), size.1.max(1));
        if self.size != size || self.targets.is_none() {
            self.reset();
            self.targets = Some([Target::new(device, size)?, Target::new(device, size)?]);
            self.size = size;
        }
        let seconds = params.limited_seconds();
        let dt = limited(dt, MAX_DT);

        let alpha = if !self.filled {
            Some(1.0)
        } else if params.hold {
            None
        } else {
            self.elapsed += dt;
            if seconds == 0.0 || (self.settling && self.elapsed >= -seconds * REST.ln()) {
                self.settling = false;
                Some(1.0)
            } else {
                // Kept in time constants: a change of `seconds` must not replay it at another rate.
                self.pending += dt / seconds;
                Some(1.0 - (-self.pending).exp()).filter(|&a| a >= MIN_ALPHA)
            }
        };
        if let Some(alpha) = alpha {
            self.draw(context, current, alpha)?;
            self.pending = 0.0;
        }
        // What came during a hold is still to be followed once it ends.
        self.held = params.hold;
        if params.hold {
            self.note_new_backdrop();
            self.pending = 0.0;
        }

        let targets = self
            .targets
            .as_ref()
            .ok_or(CaptureError::Unsupported("calm textures missing"))?;
        Ok(targets[self.latest].srv.clone())
    }

    /// Forgets the history: the next run copies its picture.
    pub(crate) fn reset(&mut self) {
        self.filled = false;
        self.held = false;
        self.settling = false;
        self.pending = 0.0;
    }

    /// Whether more runs are needed to reach the backdrop.
    pub(crate) fn is_settling(&self) -> bool {
        self.settling && !self.held
    }

    pub(crate) fn note_new_backdrop(&mut self) {
        self.settling = true;
        self.elapsed = 0.0;
    }

    /// Writes the next history into the texture that is not the latest one.
    fn draw(
        &mut self,
        context: &ID3D11DeviceContext,
        current: &ID3D11ShaderResourceView,
        alpha: f32,
    ) -> Result<(), CaptureError> {
        let Some(targets) = &self.targets else {
            return Ok(());
        };
        let next = 1 - self.latest;
        update_constant_buffer(
            context,
            &self.cbuffer,
            &CalmConstants {
                alpha,
                _pad: [0.0; 3],
            },
        )?;
        let vp = D3D11_VIEWPORT {
            TopLeftX: 0.0,
            TopLeftY: 0.0,
            Width: self.size.0 as f32,
            Height: self.size.1 as f32,
            MinDepth: 0.0,
            MaxDepth: 1.0,
        };
        let inputs = [
            Some(targets[self.latest].srv.clone()),
            Some(current.clone()),
        ];
        // SAFETY: the render target is the other texture than both inputs. It is set before the
        // inputs, so `current` may still be bound as the previous pass's target. Inputs and
        // target are unbound right after the draw.
        unsafe {
            context.IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            context.VSSetShader(&self.vs, None);
            context.PSSetShader(&self.ps, None);
            context.PSSetConstantBuffers(0, Some(&[Some(self.cbuffer.clone())]));
            context.RSSetViewports(Some(&[vp]));
            context.OMSetRenderTargets(Some(&[Some(targets[next].rtv.clone())]), None);
            context.PSSetShaderResources(0, Some(&inputs));
            context.Draw(3, 0);
            context.PSSetShaderResources(0, Some(&[None, None]));
            context.OMSetRenderTargets(None, None);
        }
        self.latest = next;
        self.filled = true;
        Ok(())
    }
}

#[cfg(test)]
#[path = "tests/selfcheck_calm.rs"]
mod selfcheck_calm;
