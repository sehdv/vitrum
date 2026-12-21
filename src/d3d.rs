//! D3D11 device creation, WinRT interop, and CPU texture readback helpers.

use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_FEATURE_LEVEL_11_0};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BOX, D3D11_CPU_ACCESS_READ, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_MAP_READ,
    D3D11_MAPPED_SUBRESOURCE, D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC, D3D11_USAGE_STAGING,
    D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11Texture2D,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::System::WinRT::Direct3D11::CreateDirect3D11DeviceFromDXGIDevice;
use windows_core::Interface;

use crate::types::{CaptureError, TextureRegion};

/// D3D11 device bundle used for Windows Graphics Capture and readback.
pub(crate) struct D3dContext {
    pub device: ID3D11Device,
    pub context: ID3D11DeviceContext,
    pub winrt_device: IDirect3DDevice,
}

impl D3dContext {
    /// Creates a hardware D3D11 device with BGRA support and wraps it as a WinRT `IDirect3DDevice`.
    pub(crate) fn new() -> Result<Self, CaptureError> {
        let mut device = None;
        let mut context = None;
        let feature_levels = [D3D_FEATURE_LEVEL_11_0];

        // SAFETY: Output pointers are valid local Option slots; all parameters match Win32 docs.
        unsafe {
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                windows::Win32::Foundation::HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                Some(&feature_levels),
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )
            .map_err(|e| CaptureError::win("D3D11CreateDevice", e))?;
        }

        let device = device.ok_or(CaptureError::Unsupported("D3D11CreateDevice returned null"))?;
        let context = context.ok_or(CaptureError::Unsupported(
            "D3D11CreateDevice returned null context",
        ))?;

        let dxgi_device: IDXGIDevice = device
            .cast()
            .map_err(|e| CaptureError::win("ID3D11Device::cast::<IDXGIDevice>", e))?;

        // SAFETY: `dxgi_device` is a valid live IDXGIDevice; CreateDirect3D11DeviceFromDXGIDevice
        // returns an owning IInspectable wrapper for the WinRT IDirect3DDevice.
        let inspectable = unsafe { CreateDirect3D11DeviceFromDXGIDevice(&dxgi_device) }
            .map_err(|e| CaptureError::win("CreateDirect3D11DeviceFromDXGIDevice", e))?;
        let winrt_device: IDirect3DDevice = inspectable
            .cast()
            .map_err(|e| CaptureError::win("cast::<IDirect3DDevice>", e))?;

        Ok(Self {
            device,
            context,
            winrt_device,
        })
    }

    /// Copies a sub-rectangle of a GPU BGRA8 texture into a tightly-packed CPU byte buffer.
    pub(crate) fn readback_region_bgra(
        &self,
        source: &ID3D11Texture2D,
        region: TextureRegion,
    ) -> Result<Vec<u8>, CaptureError> {
        if region.width == 0 || region.height == 0 {
            return Err(CaptureError::EmptyRegion);
        }

        let mut src_desc = D3D11_TEXTURE2D_DESC::default();
        // SAFETY: `source` is a valid live D3D11 texture.
        unsafe { source.GetDesc(&mut src_desc) };

        let right = region
            .x
            .checked_add(region.width)
            .ok_or(CaptureError::EmptyRegion)?;
        let bottom = region
            .y
            .checked_add(region.height)
            .ok_or(CaptureError::EmptyRegion)?;
        if right > src_desc.Width || bottom > src_desc.Height {
            return Err(CaptureError::EmptyRegion);
        }

        let desc = D3D11_TEXTURE2D_DESC {
            Width: region.width,
            Height: region.height,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: D3D11_USAGE_STAGING,
            BindFlags: 0,
            CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
            MiscFlags: 0,
        };

        let mut staging: Option<ID3D11Texture2D> = None;
        // SAFETY: `desc` is valid for a 2D staging texture and `staging` is a valid out-pointer.
        unsafe {
            self.device
                .CreateTexture2D(&desc, None, Some(&mut staging))
                .map_err(|e| CaptureError::win("CreateTexture2D(staging)", e))?;
        }
        let staging = staging.ok_or(CaptureError::Unsupported("staging texture was null"))?;

        let src_box = D3D11_BOX {
            left: region.x,
            top: region.y,
            front: 0,
            right: region.x.saturating_add(region.width),
            bottom: region.y.saturating_add(region.height),
            back: 1,
        };

        // SAFETY: `source` and `staging` are live textures on the same D3D11 device and `src_box`
        // matches the staging texture's dimensions.
        unsafe {
            self.context
                .CopySubresourceRegion(&staging, 0, 0, 0, 0, source, 0, Some(&src_box));
        }

        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        // SAFETY: `staging` was created with D3D11_USAGE_STAGING and D3D11_CPU_ACCESS_READ.
        unsafe {
            self.context
                .Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))
                .map_err(|e| CaptureError::win("ID3D11DeviceContext::Map", e))?;
        }

        let result = copy_mapped_rows(
            mapped.pData.cast::<u8>(),
            mapped.RowPitch as usize,
            region.width as usize,
            region.height as usize,
        );

        // SAFETY: `staging` subresource 0 was just successfully mapped above.
        unsafe {
            self.context.Unmap(&staging, 0);
        }

        result
    }
}

/// Copies `height` rows of `width * 4` bytes from a pitched staging buffer into a tightly packed vec.
fn copy_mapped_rows(
    base: *const u8,
    row_pitch: usize,
    width: usize,
    height: usize,
) -> Result<Vec<u8>, CaptureError> {
    let row_bytes = width
        .checked_mul(4)
        .ok_or(CaptureError::Unsupported("staging row width overflow"))?;
    let total_bytes = row_bytes
        .checked_mul(height)
        .ok_or(CaptureError::Unsupported("staging buffer size overflow"))?;
    let max_span = row_pitch
        .checked_mul(height)
        .ok_or(CaptureError::Unsupported("staging pitch * height overflow"))?;
    if base.is_null() || row_pitch < row_bytes || max_span > isize::MAX as usize {
        return Err(CaptureError::Unsupported("invalid mapped staging pitch"));
    }

    let mut out = vec![0u8; total_bytes];
    for y in 0..height {
        // SAFETY: Caller guarantees `base` points to a mapped D3D11 staging buffer with at least
        // `height * row_pitch` readable bytes and `row_pitch >= row_bytes`.
        let src_row = unsafe { std::slice::from_raw_parts(base.add(y * row_pitch), row_bytes) };
        let dst_row = &mut out[y * row_bytes..(y + 1) * row_bytes];
        dst_row.copy_from_slice(src_row);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copy_mapped_rows_strips_row_pitch_padding() {
        // 2x2 BGRA image (8 bytes/row) stored with a 16-byte row pitch.
        let pitched: [u8; 32] = [
            1, 2, 3, 4, 5, 6, 7, 8, 99, 99, 99, 99, 99, 99, 99, 99, // row 0 + padding
            9, 10, 11, 12, 13, 14, 15, 16, 88, 88, 88, 88, 88, 88, 88, 88, // row 1 + padding
        ];
        let packed = copy_mapped_rows(pitched.as_ptr(), 16, 2, 2).expect("valid copy");
        assert_eq!(
            packed,
            vec![1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16]
        );
    }

    #[test]
    fn copy_mapped_rows_rejects_null_or_undersized_pitch() {
        assert!(copy_mapped_rows(std::ptr::null(), 16, 2, 2).is_err());
        let buf = [0u8; 8];
        assert!(copy_mapped_rows(buf.as_ptr(), 4, 2, 1).is_err());
    }

    #[test]
    fn copy_mapped_rows_rejects_size_overflow() {
        let buf = [0u8; 4];
        assert!(copy_mapped_rows(buf.as_ptr(), usize::MAX, usize::MAX, 1).is_err());
        assert!(copy_mapped_rows(buf.as_ptr(), usize::MAX, 1024, usize::MAX).is_err());
    }
    #[test]
    fn copy_mapped_rows_rejects_row_pitch_height_overflow() {
        let buf = [1u8, 2, 3, 4];
        assert!(
            copy_mapped_rows(buf.as_ptr(), (usize::MAX / 2) + 1, 0, 3).is_err(),
            "height * row_pitch overflow must return Err instead of overflowing"
        );
        assert!(
            copy_mapped_rows(buf.as_ptr(), isize::MAX as usize, 0, 2).is_err(),
            "height * row_pitch exceeding isize::MAX must return Err"
        );
        assert_eq!(
            copy_mapped_rows(buf.as_ptr(), 4, 1, 0).expect("zero-height copy"),
            Vec::<u8>::new()
        );
        assert_eq!(
            copy_mapped_rows(buf.as_ptr(), 4, 1, 1).expect("1x1 copy"),
            vec![1, 2, 3, 4]
        );
    }
}
