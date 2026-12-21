//! Lower-target DirectComposition swap chain presenter (`topmost = false`).
//!
//! Creates a premultiplied-alpha flip-model swap chain bound to the lower DirectComposition
//! target of an `HWND`, leaving the upper target (`topmost = true`) free for the host UI.

use std::ffi::c_void;

use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct3D11::{ID3D11Device, ID3D11RenderTargetView, ID3D11Texture2D};
use windows::Win32::Graphics::DirectComposition::{
    DCompositionCreateDevice, IDCompositionDevice, IDCompositionTarget, IDCompositionVisual,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory2, DXGI_CREATE_FACTORY_FLAGS, DXGI_PRESENT, DXGI_SCALING_STRETCH,
    DXGI_SWAP_CHAIN_DESC1, DXGI_SWAP_CHAIN_FLAG, DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
    DXGI_USAGE_RENDER_TARGET_OUTPUT, IDXGIDevice, IDXGIFactory2, IDXGISwapChain1,
};
use windows_core::Interface;

use crate::types::{CaptureError, Hwnd};

/// Maximum dimension accepted by D3D11 textures and swap chains.
pub const MAX_SURFACE_DIM: u32 = 16_384;

/// Clamps a requested swap chain dimension into the valid D3D11 range `1..=MAX_SURFACE_DIM`.
#[must_use]
pub const fn clamp_surface_size(width: u32, height: u32) -> (u32, u32) {
    let w = if width == 0 {
        1
    } else if width > MAX_SURFACE_DIM {
        MAX_SURFACE_DIM
    } else {
        width
    };
    let h = if height == 0 {
        1
    } else if height > MAX_SURFACE_DIM {
        MAX_SURFACE_DIM
    } else {
        height
    };
    (w, h)
}

/// Presents GPU-rendered glass onto the lower DirectComposition target of a window.
pub(crate) struct DirectCompPresenter {
    dcomp_device: IDCompositionDevice,
    target: IDCompositionTarget,
    visual: IDCompositionVisual,
    swap_chain: IDXGISwapChain1,
    rtv: Option<ID3D11RenderTargetView>,
    width: u32,
    height: u32,
}

impl DirectCompPresenter {
    /// Attaches a premultiplied-alpha swap chain to the lower DirectComposition target
    /// (`topmost = false`) of `hwnd`.
    pub(crate) fn new(
        device: &ID3D11Device,
        hwnd: Hwnd,
        width: u32,
        height: u32,
    ) -> Result<Self, CaptureError> {
        let (width, height) = clamp_surface_size(width, height);
        let dxgi_device: IDXGIDevice = device
            .cast()
            .map_err(|e| CaptureError::win("ID3D11Device::cast::<IDXGIDevice>", e))?;

        // SAFETY: `dxgi_device` is a valid live IDXGIDevice.
        let dcomp_device: IDCompositionDevice =
            unsafe { DCompositionCreateDevice(&dxgi_device) }
                .map_err(|e| CaptureError::win("DCompositionCreateDevice", e))?;

        // SAFETY: `CreateDXGIFactory2` creates a standard DXGI factory with no preconditions.
        let factory: IDXGIFactory2 = unsafe { CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0)) }
            .map_err(|e| CaptureError::win("CreateDXGIFactory2", e))?;

        let sc_desc = DXGI_SWAP_CHAIN_DESC1 {
            Width: width,
            Height: height,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            Stereo: false.into(),
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
            BufferCount: 2,
            Scaling: DXGI_SCALING_STRETCH,
            SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
            AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
            Flags: 0,
        };

        // SAFETY: `device` is a live D3D11 device and `sc_desc` describes a valid composition swap chain.
        let swap_chain = unsafe { factory.CreateSwapChainForComposition(device, &sc_desc, None) }
            .map_err(|e| CaptureError::win("CreateSwapChainForComposition", e))?;

        let raw_hwnd = HWND(hwnd.0 as *mut c_void);
        // SAFETY: `topmost = false` binds the lower DirectComposition target so the host UI
        // (e.g. GPUI) keeps the upper target (`topmost = true`) above the glass.
        let target = unsafe { dcomp_device.CreateTargetForHwnd(raw_hwnd, false) }
            .map_err(|e| CaptureError::win("CreateTargetForHwnd(topmost=false)", e))?;

        // SAFETY: Creating a visual, attaching the swap chain, setting it as root, and committing.
        let visual = unsafe { dcomp_device.CreateVisual() }
            .map_err(|e| CaptureError::win("CreateVisual", e))?;
        unsafe {
            visual
                .SetContent(&swap_chain)
                .map_err(|e| CaptureError::win("IDCompositionVisual::SetContent", e))?;
            target
                .SetRoot(&visual)
                .map_err(|e| CaptureError::win("IDCompositionTarget::SetRoot", e))?;
            dcomp_device
                .Commit()
                .map_err(|e| CaptureError::win("IDCompositionDevice::Commit", e))?;
        }

        let rtv = create_backbuffer_rtv(device, &swap_chain)?;

        Ok(Self {
            dcomp_device,
            target,
            visual,
            swap_chain,
            rtv: Some(rtv),
            width,
            height,
        })
    }

    /// Resizes the swap chain if the target dimensions changed.
    pub(crate) fn resize(
        &mut self,
        device: &ID3D11Device,
        width: u32,
        height: u32,
    ) -> Result<(), CaptureError> {
        let (width, height) = clamp_surface_size(width, height);
        if self.width == width && self.height == height {
            return Ok(());
        }

        // Release our reference to buffer 0 before ResizeBuffers.
        self.rtv = None;

        // SAFETY: Backbuffer RTV was released above; dimensions are clamped to valid D3D11 bounds.
        unsafe {
            self.swap_chain
                .ResizeBuffers(
                    2,
                    width,
                    height,
                    DXGI_FORMAT_B8G8R8A8_UNORM,
                    DXGI_SWAP_CHAIN_FLAG(0),
                )
                .map_err(|e| CaptureError::win("IDXGISwapChain1::ResizeBuffers", e))?;
        }

        self.rtv = Some(create_backbuffer_rtv(device, &self.swap_chain)?);
        self.width = width;
        self.height = height;
        Ok(())
    }

    /// Returns the render target view for the current backbuffer.
    pub(crate) fn backbuffer_rtv(&self) -> Result<&ID3D11RenderTargetView, CaptureError> {
        self.rtv.as_ref().ok_or(CaptureError::Unsupported(
            "swap chain backbuffer RTV missing",
        ))
    }

    /// Current swap chain pixel dimensions.
    pub(crate) fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    /// Presents the rendered backbuffer to DirectComposition.
    pub(crate) fn present(&self) -> Result<(), CaptureError> {
        // SAFETY: Standard DXGI swap chain present on a composition swap chain.
        let hr = unsafe { self.swap_chain.Present(0, DXGI_PRESENT(0)) };
        hr.ok()
            .map_err(|e| CaptureError::win("IDXGISwapChain1::Present", e))
    }
}

impl Drop for DirectCompPresenter {
    fn drop(&mut self) {
        self.rtv = None;
        // SAFETY: Detaching visual content and root ensures DirectComposition releases
        // the lower target cleanly when the backdrop is dropped.
        unsafe {
            let _ = self.visual.SetContent(None);
            let _ = self.target.SetRoot(None);
            let _ = self.dcomp_device.Commit();
        }
    }
}

fn create_backbuffer_rtv(
    device: &ID3D11Device,
    swap_chain: &IDXGISwapChain1,
) -> Result<ID3D11RenderTargetView, CaptureError> {
    // SAFETY: Buffer 0 always exists on a valid swap chain.
    let backbuffer: ID3D11Texture2D = unsafe { swap_chain.GetBuffer(0) }
        .map_err(|e| CaptureError::win("IDXGISwapChain1::GetBuffer(0)", e))?;
    let mut rtv = None;
    // SAFETY: `backbuffer` is a render-target texture owned by `swap_chain`.
    unsafe { device.CreateRenderTargetView(&backbuffer, None, Some(&mut rtv)) }
        .map_err(|e| CaptureError::win("CreateRenderTargetView(backbuffer)", e))?;
    rtv.ok_or(CaptureError::Unsupported("backbuffer RTV null"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamp_surface_size_guards_zero_and_d3d11_max() {
        assert_eq!(clamp_surface_size(0, 0), (1, 1));
        assert_eq!(clamp_surface_size(1920, 1080), (1920, 1080));
        assert_eq!(
            clamp_surface_size(20_000, 99_999),
            (MAX_SURFACE_DIM, MAX_SURFACE_DIM)
        );
    }
}
