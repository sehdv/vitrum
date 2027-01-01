//! The flat colour a pane shows in place of the screen.

use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_SHADER_RESOURCE, D3D11_SUBRESOURCE_DATA, D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT,
    ID3D11Device, ID3D11DeviceContext, ID3D11ShaderResourceView,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};

use crate::blur::BlurPyramid;
use crate::look::ResolvedLook;
use crate::renderer::GlassOptions;
use crate::surface::SurfaceRelief;
use crate::types::{CaptureError, compute_bgra_stats};

/// The flat colour a solid pane shows in place of the screen, with its 1x1 texture.
#[derive(Default)]
pub(crate) struct SolidBackdrop {
    pub(crate) rgb: Option<[f32; 3]>,
    pub(crate) view: Option<ID3D11ShaderResourceView>,
}

impl SolidBackdrop {
    /// Returns `true` if the colour changed.
    pub(crate) fn set(&mut self, rgb: Option<[f32; 3]>) -> bool {
        let rgb = rgb.map(|c| {
            c.map(|v| {
                if v.is_finite() {
                    v.clamp(0.0, 1.0)
                } else {
                    0.0
                }
            })
        });
        if self.rgb == rgb {
            return false;
        }
        *self = Self { rgb, view: None };
        true
    }

    pub(crate) fn bgra(&self) -> Option<[u8; 4]> {
        self.rgb.map(|[r, g, b]| {
            let byte = |v: f32| (v * 255.0).round() as u8;
            [byte(b), byte(g), byte(r), 255]
        })
    }

    /// The brightness that picks the tone: the solid colour's own, else the screen's.
    pub(crate) fn luma(&self, screen_luma: f32) -> f32 {
        self.bgra()
            .and_then(|texel| compute_bgra_stats(&texel))
            .map_or(screen_luma, |stats| stats.mean_luma)
    }

    /// The options and look the shader gets. A solid pane is filled with its own
    /// colour, with nothing over it that would shade or light the flat middle.
    pub(crate) fn pane(
        &self,
        mut options: GlassOptions,
        screen_luma: f32,
    ) -> (GlassOptions, ResolvedLook) {
        let mut look = options.look.resolve(self.luma(screen_luma));
        if let Some(rgb) = self.rgb {
            look.tint_rgb = rgb;
            look.tint_alpha = 1.0;
            // Applied before the tint, so it matters while presence is below 1.
            look.saturation = 1.0;
            look.grain = 0.0;
            options.cursor_sheen = 0.0;
            options.look.surface = SurfaceRelief::SMOOTH;
        }
        (options, look)
    }

    /// The solid texture's view, made on first use.
    pub(crate) fn view(
        &mut self,
        device: &ID3D11Device,
    ) -> Result<Option<ID3D11ShaderResourceView>, CaptureError> {
        if self.view.is_none()
            && let Some(texel) = self.bgra()
        {
            let desc = D3D11_TEXTURE2D_DESC {
                Width: 1,
                Height: 1,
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
            let data = D3D11_SUBRESOURCE_DATA {
                pSysMem: texel.as_ptr().cast(),
                SysMemPitch: 4,
                SysMemSlicePitch: 0,
            };
            let mut texture = None;
            // SAFETY: `data` points at the one BGRA8 texel that `desc` describes.
            unsafe { device.CreateTexture2D(&desc, Some(&data), Some(&mut texture)) }
                .map_err(|e| CaptureError::win("CreateTexture2D(solid)", e))?;
            let texture = texture.ok_or(CaptureError::Unsupported("solid texture null"))?;
            let mut view = None;
            // SAFETY: `texture` has the shader-resource bind flag.
            unsafe { device.CreateShaderResourceView(&texture, None, Some(&mut view)) }
                .map_err(|e| CaptureError::win("CreateShaderResourceView(solid)", e))?;
            self.view = Some(view.ok_or(CaptureError::Unsupported("solid SRV null"))?);
        }
        Ok(self.view.clone())
    }
}

/// The sharp and blurred views the glass shader reads. A solid pane gets its
/// colour in both and runs no blur pass.
#[allow(clippy::too_many_arguments)]
pub(crate) fn backdrop_views(
    solid: &mut SolidBackdrop,
    blur: &mut BlurPyramid,
    device: &ID3D11Device,
    context: &ID3D11DeviceContext,
    screen: &ID3D11ShaderResourceView,
    screen_size: (u32, u32),
    uv_rect: [f32; 4],
    blur_base: (u32, u32),
    passes: usize,
    offset: f32,
) -> Result<(ID3D11ShaderResourceView, ID3D11ShaderResourceView), CaptureError> {
    if let Some(view) = solid.view(device)? {
        blur.clear_last_depth();
        return Ok((view.clone(), view));
    }
    let blurred = if passes == 0 {
        blur.clear_last_depth();
        screen.clone()
    } else {
        let (view, _, _) = blur.run(
            device,
            context,
            screen,
            screen_size,
            uv_rect,
            blur_base,
            passes,
            offset,
        )?;
        view.clone()
    };
    Ok((screen.clone(), blurred))
}

/// A new screen frame alone is no reason to redraw a solid pane.
pub(crate) fn needs_redraw(
    new_frame: bool,
    solid: bool,
    bounds_changed: bool,
    dirty: bool,
    animating: bool,
) -> bool {
    (new_frame && !solid) || bounds_changed || dirty || animating
}
