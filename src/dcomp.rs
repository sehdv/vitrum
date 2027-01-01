//! Lower-target DirectComposition swap chain presenter (`topmost = false`).
//!
//! Creates a premultiplied-alpha flip-model swap chain bound to the lower DirectComposition
//! target of an `HWND`, leaving the upper target (`topmost = true`) free for the host UI.
//! Supports waitable low-latency frame synchronization (`SetMaximumFrameLatency(1)`) and
//! `IDXGISwapChain1::Present1` dirty-rectangle presentation hints.

use std::ffi::c_void;

use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, RECT, WAIT_OBJECT_0};
use windows::Win32::Graphics::Direct3D11::{ID3D11Device, ID3D11RenderTargetView, ID3D11Texture2D};
use windows::Win32::Graphics::DirectComposition::{
    DCompositionCreateDevice, IDCompositionDevice, IDCompositionTarget, IDCompositionVisual,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory2, DXGI_CREATE_FACTORY_FLAGS, DXGI_PRESENT, DXGI_PRESENT_PARAMETERS,
    DXGI_SCALING_STRETCH, DXGI_SWAP_CHAIN_DESC1, DXGI_SWAP_CHAIN_FLAG,
    DXGI_SWAP_CHAIN_FLAG_FRAME_LATENCY_WAITABLE_OBJECT, DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
    DXGI_USAGE_RENDER_TARGET_OUTPUT, IDXGIDevice, IDXGIFactory2, IDXGISwapChain1, IDXGISwapChain2,
};
use windows::Win32::System::Threading::WaitForSingleObjectEx;
use windows_core::Interface;

use crate::types::{CaptureError, Hwnd, ScreenRect};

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

/// Sanitizes a swapchain-local dirty rectangle into a non-empty `RECT` within `width x height`.
#[must_use]
pub fn sanitize_dirty_rect(dirty: ScreenRect, width: u32, height: u32) -> Option<RECT> {
    if width == 0 || height == 0 {
        return None;
    }
    let max_w = width.min(i32::MAX as u32) as i32;
    let max_h = height.min(i32::MAX as u32) as i32;
    let left = dirty.left.clamp(0, max_w);
    let top = dirty.top.clamp(0, max_h);
    let right = dirty.right.clamp(0, max_w);
    let bottom = dirty.bottom.clamp(0, max_h);
    if right <= left || bottom <= top {
        return None;
    }
    if left == 0 && top == 0 && right == max_w && bottom == max_h {
        return None;
    }
    Some(RECT {
        left,
        top,
        right,
        bottom,
    })
}

/// Presents GPU-rendered glass onto the lower DirectComposition target of a window.
pub(crate) struct DirectCompPresenter {
    dcomp_device: IDCompositionDevice,
    target: IDCompositionTarget,
    visual: IDCompositionVisual,
    swap_chain: IDXGISwapChain1,
    swap_chain_flags: u32,
    waitable_handle: Option<HANDLE>,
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

        let raw_hwnd = HWND(hwnd.0 as *mut c_void);
        // Before the swap chain: a refused window must not make one, which would stay until a flush.
        // SAFETY: `topmost = false` binds the lower DirectComposition target so the host UI
        // (e.g. GPUI) keeps the upper target (`topmost = true`) above the glass.
        let target = unsafe { dcomp_device.CreateTargetForHwnd(raw_hwnd, false) }
            .map_err(|e| CaptureError::win("CreateTargetForHwnd(topmost=false)", e))?;

        // SAFETY: `CreateDXGIFactory2` creates a standard DXGI factory with no preconditions.
        let factory: IDXGIFactory2 = unsafe { CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0)) }
            .map_err(|e| CaptureError::win("CreateDXGIFactory2", e))?;

        let make_desc = |flags: u32| DXGI_SWAP_CHAIN_DESC1 {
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
            Flags: flags,
        };

        let wait_flag = DXGI_SWAP_CHAIN_FLAG_FRAME_LATENCY_WAITABLE_OBJECT.0 as u32;
        // Prefer low-latency waitable swap chain; fall back cleanly if adapter/WARP declines it.
        // SAFETY: `device` is a live D3D11 device and `make_desc` describes a valid composition swap chain.
        let (swap_chain, swap_chain_flags) = match unsafe {
            factory.CreateSwapChainForComposition(device, &make_desc(wait_flag), None)
        } {
            Ok(sc) => (sc, wait_flag),
            Err(_) => {
                // SAFETY: Retry without waitable flag for drivers without waitable composition support.
                let sc =
                    unsafe { factory.CreateSwapChainForComposition(device, &make_desc(0), None) }
                        .map_err(|e| CaptureError::win("CreateSwapChainForComposition", e))?;
                (sc, 0)
            }
        };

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

        // Taken last: nothing below can fail, so only `Drop` has to close the handle.
        let waitable_handle = if swap_chain_flags != 0 {
            if let Ok(sc2) = swap_chain.cast::<IDXGISwapChain2>() {
                // SAFETY: Cap frame queue latency to 1 frame and take ownership of waitable event handle.
                unsafe {
                    let _ = sc2.SetMaximumFrameLatency(1);
                    let handle = sc2.GetFrameLatencyWaitableObject();
                    if handle.is_invalid() {
                        None
                    } else {
                        Some(handle)
                    }
                }
            } else {
                None
            }
        } else {
            None
        };

        Ok(Self {
            dcomp_device,
            target,
            visual,
            swap_chain,
            swap_chain_flags,
            waitable_handle,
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
                    DXGI_SWAP_CHAIN_FLAG(self.swap_chain_flags as i32),
                )
                .map_err(|e| CaptureError::win("IDXGISwapChain1::ResizeBuffers", e))?;
        }

        self.rtv = Some(create_backbuffer_rtv(device, &self.swap_chain)?);
        self.width = width;
        self.height = height;
        Ok(())
    }

    /// Non-blocking or bounded wait on the swap chain's frame latency object (`timeout_ms = 0` polls).
    #[allow(dead_code)]
    pub(crate) fn wait_ready(&self, timeout_ms: u32) -> bool {
        match self.waitable_handle {
            Some(handle) => {
                // SAFETY: `handle` is owned by `self` and remains valid until `Drop`.
                unsafe { WaitForSingleObjectEx(handle, timeout_ms, false) == WAIT_OBJECT_0 }
            }
            None => true,
        }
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

    /// Presents the full backbuffer to DirectComposition.
    pub(crate) fn present(&self) -> Result<(), CaptureError> {
        self.present_dirty(None)
    }

    /// Presents the backbuffer with an optional swapchain-local dirty rectangle hint via `Present1`.
    pub(crate) fn present_dirty(&self, dirty: Option<ScreenRect>) -> Result<(), CaptureError> {
        if let Some(mut rect) = dirty.and_then(|d| sanitize_dirty_rect(d, self.width, self.height))
        {
            let params = DXGI_PRESENT_PARAMETERS {
                DirtyRectsCount: 1,
                pDirtyRects: &raw mut rect,
                pScrollRect: std::ptr::null_mut(),
                pScrollOffset: std::ptr::null_mut(),
            };
            // SAFETY: `rect` is a valid stack `RECT` live for the `Present1` call.
            let hr = unsafe { self.swap_chain.Present1(0, DXGI_PRESENT(0), &params) };
            return hr
                .ok()
                .map_err(|e| CaptureError::win("IDXGISwapChain1::Present1", e));
        }

        // SAFETY: Standard DXGI swap chain full present on a composition swap chain.
        let hr = unsafe { self.swap_chain.Present(0, DXGI_PRESENT(0)) };
        hr.ok()
            .map_err(|e| CaptureError::win("IDXGISwapChain1::Present", e))
    }

    /// Hints to D3D11/DXGI that the presented swapchain backbuffer contents can be discarded,
    /// avoiding tile/compression read-back bandwidth on the next frame.
    pub(crate) fn discard_backbuffer(
        &self,
        context: &windows::Win32::Graphics::Direct3D11::ID3D11DeviceContext,
    ) {
        if let Some(rtv) = self.rtv.as_ref()
            && let Ok(ctx1) =
                context.cast::<windows::Win32::Graphics::Direct3D11::ID3D11DeviceContext1>()
        {
            // SAFETY: `rtv` is an active default-usage swap chain render target view.
            unsafe {
                ctx1.DiscardView(rtv);
            }
        }
    }
}

impl Drop for DirectCompPresenter {
    fn drop(&mut self) {
        self.rtv = None;
        if let Some(handle) = self.waitable_handle.take() {
            // SAFETY: Owned waitable handle returned by `GetFrameLatencyWaitableObject`.
            unsafe {
                let _ = CloseHandle(handle);
            }
        }
        // SAFETY: Detaching visual content and root ensures DirectComposition releases
        // the lower target cleanly when the backdrop is dropped.
        unsafe {
            let _ = self.visual.SetContent(None);
            let _ = self.target.SetRoot(None);
            let _ = self.dcomp_device.Commit();
        }
        // Windows destroys a released swap chain only at a flush of its device context.
        // shortcut: the fields are released after this, so the last dropped chain waits for the
        // next flush; put `swap_chain` in an `Option` if that ever matters.
        // SAFETY: A live swap chain; `drop` runs on the thread that owns the presenter, which is
        // not `Send`, and so on the one that uses the immediate context.
        unsafe {
            if let Ok(device) = self.swap_chain.GetDevice::<ID3D11Device>()
                && let Ok(context) = device.GetImmediateContext()
            {
                context.Flush();
            }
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
#[path = "tests/selfcheck_dcomp_handle.rs"]
mod selfcheck_dcomp_handle;

#[cfg(test)]
#[path = "tests/selfcheck_dcomp_taken.rs"]
mod selfcheck_dcomp_taken;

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

    #[test]
    fn sanitize_dirty_rect_clamps_partial_and_rejects_empty_or_full() {
        // Partial sub-rect is clamped inside 800x600.
        let r = sanitize_dirty_rect(
            ScreenRect {
                left: -20,
                top: 10,
                right: 200,
                bottom: 900,
            },
            800,
            600,
        )
        .expect("partial dirty rect");
        assert_eq!((r.left, r.top, r.right, r.bottom), (0, 10, 200, 600));

        // Inverted or zero-area rect returns None.
        assert!(
            sanitize_dirty_rect(
                ScreenRect {
                    left: 50,
                    top: 10,
                    right: 50,
                    bottom: 80
                },
                800,
                600
            )
            .is_none()
        );
        // Full-frame dirty rect omits Present1 dirty array.
        assert!(
            sanitize_dirty_rect(
                ScreenRect {
                    left: 0,
                    top: 0,
                    right: 800,
                    bottom: 600
                },
                800,
                600
            )
            .is_none()
        );
    }
}
