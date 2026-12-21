//! D3D11 device creation, WinRT interop, and CPU texture readback helpers.

use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_UNKNOWN, D3D_DRIVER_TYPE_WARP, D3D_FEATURE_LEVEL_11_0,
};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BOX, D3D11_CPU_ACCESS_READ, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_MAP_READ,
    D3D11_MAPPED_SUBRESOURCE, D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC, D3D11_USAGE_STAGING,
    D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11ShaderResourceView,
    ID3D11Texture2D,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE, IDXGIAdapter1, IDXGIDevice, IDXGIDevice3,
    IDXGIFactory4,
};
use windows::Win32::Graphics::Gdi::HMONITOR;
use windows::Win32::System::WinRT::Direct3D11::CreateDirect3D11DeviceFromDXGIDevice;
use windows_core::Interface;

use crate::types::{CaptureError, TextureRegion};

/// Bounded ring cache of `ID3D11ShaderResourceView`s keyed by COM texture pointer identity.
///
/// WGC frame pools recycle 2–3 `ID3D11Texture2D` buffers; caching their SRVs avoids allocating
/// a new COM view object on every rendered frame.
pub(crate) struct SrvCache {
    entries: Vec<(usize, ID3D11ShaderResourceView)>,
    next_evict: usize,
    capacity: usize,
}

impl SrvCache {
    pub(crate) fn new(capacity: usize) -> Self {
        let capacity = capacity.max(1);
        Self {
            entries: Vec::with_capacity(capacity),
            next_evict: 0,
            capacity,
        }
    }

    /// Returns a cached SRV for `texture`, creating and inserting one on miss.
    pub(crate) fn get_or_create(
        &mut self,
        device: &ID3D11Device,
        texture: &ID3D11Texture2D,
    ) -> Result<ID3D11ShaderResourceView, CaptureError> {
        let key = texture.as_raw() as usize;
        if let Some((_, srv)) = self.entries.iter().find(|(k, _)| *k == key) {
            return Ok(srv.clone());
        }

        let mut srv = None;
        // SAFETY: `texture` is a valid live D3D11 texture with shader-resource bind support.
        unsafe { device.CreateShaderResourceView(texture, None, Some(&mut srv)) }
            .map_err(|e| CaptureError::win("CreateShaderResourceView(cache)", e))?;
        let srv = srv.ok_or(CaptureError::Unsupported("CreateShaderResourceView null"))?;

        if self.entries.len() < self.capacity {
            self.entries.push((key, srv.clone()));
        } else {
            self.entries[self.next_evict] = (key, srv.clone());
            self.next_evict = (self.next_evict + 1) % self.capacity;
        }
        Ok(srv)
    }

    #[cfg(test)]
    fn len(&self) -> usize {
        self.entries.len()
    }
}

/// D3D11 device bundle used for Windows Graphics Capture, blur, shading, and readback.
pub(crate) struct D3dContext {
    pub device: ID3D11Device,
    pub context: ID3D11DeviceContext,
    pub winrt_device: IDirect3DDevice,
}

impl D3dContext {
    /// Creates a D3D11 device on the default hardware adapter (falling back to WARP if none).
    #[allow(dead_code)]
    pub(crate) fn new() -> Result<Self, CaptureError> {
        Self::new_for_monitor(None)
    }

    /// Creates a D3D11 device preferring the DXGI adapter that drives `monitor` (important on
    /// dual-GPU laptops to avoid cross-adapter copies and to enable DXGI Desktop Duplication).
    pub(crate) fn new_for_monitor(monitor: Option<HMONITOR>) -> Result<Self, CaptureError> {
        let adapter = monitor.and_then(find_adapter_for_monitor);
        let (device, context) = create_d3d11_device(adapter.as_ref())?;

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

/// Finds the non-software DXGI adapter owning `target_monitor`, if any.
fn find_adapter_for_monitor(target_monitor: HMONITOR) -> Option<IDXGIAdapter1> {
    if target_monitor.is_invalid() {
        return None;
    }
    // SAFETY: `CreateDXGIFactory1` creates a standard DXGI factory with no preconditions.
    let factory: IDXGIFactory4 = unsafe { CreateDXGIFactory1() }.ok()?;
    let mut adapter_idx = 0u32;
    loop {
        // SAFETY: Enumerating adapters until `DXGI_ERROR_NOT_FOUND`.
        let Ok(adapter) = (unsafe { factory.EnumAdapters1(adapter_idx) }) else {
            return None;
        };
        adapter_idx += 1;

        // SAFETY: `GetDesc1` writes adapter metadata for a valid adapter.
        if let Ok(desc) = unsafe { adapter.GetDesc1() }
            && (desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32) != 0
        {
            continue;
        }

        let mut out_idx = 0u32;
        loop {
            // SAFETY: Enumerating outputs of `adapter` until `DXGI_ERROR_NOT_FOUND`.
            let Ok(output) = (unsafe { adapter.EnumOutputs(out_idx) }) else {
                break;
            };
            out_idx += 1;
            // SAFETY: `GetDesc` populates `DXGI_OUTPUT_DESC` for a valid output.
            if let Ok(out_desc) = unsafe { output.GetDesc() }
                && out_desc.Monitor == target_monitor
            {
                return Some(adapter);
            }
        }
    }
}

/// Creates a D3D11 device on `preferred_adapter`, falling back to default hardware, then WARP.
fn create_d3d11_device(
    preferred_adapter: Option<&IDXGIAdapter1>,
) -> Result<(ID3D11Device, ID3D11DeviceContext), CaptureError> {
    let feature_levels = [D3D_FEATURE_LEVEL_11_0];
    let try_create = |adapter: Option<&IDXGIAdapter1>, driver| {
        let base_adapter: Option<windows::Win32::Graphics::Dxgi::IDXGIAdapter> =
            adapter.and_then(|a| a.cast().ok());
        let mut device = None;
        let mut context = None;
        // SAFETY: Output pointers are valid local Option slots; `base_adapter` is live if Some.
        unsafe {
            D3D11CreateDevice(
                base_adapter.as_ref(),
                driver,
                windows::Win32::Foundation::HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                Some(&feature_levels),
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )?;
        }
        match (device, context) {
            (Some(d), Some(c)) => Ok((d, c)),
            _ => Err(windows_core::Error::from_hresult(
                windows::Win32::Foundation::E_FAIL,
            )),
        }
    };

    if let Some(adapter) = preferred_adapter
        && let Ok(pair) = try_create(Some(adapter), D3D_DRIVER_TYPE_UNKNOWN)
    {
        return Ok(pair);
    }
    if let Ok(pair) = try_create(None, D3D_DRIVER_TYPE_HARDWARE) {
        return Ok(pair);
    }
    try_create(None, D3D_DRIVER_TYPE_WARP)
        .map_err(|e| CaptureError::win("D3D11CreateDevice(WARP fallback)", e))
}

/// Hints the DXGI runtime to release temporary driver-managed VRAM caches when idle.
pub(crate) fn trim_vram(device: &ID3D11Device) {
    if let Ok(dxgi3) = device.cast::<IDXGIDevice3>() {
        // SAFETY: `dxgi3` is a live `IDXGIDevice3` on this D3D11 device; `Trim` is thread-safe
        // for driver-managed allocations when idle.
        unsafe { dxgi3.Trim() };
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

    #[test]
    fn find_adapter_rejects_null_monitor_and_device_creation_succeeds() {
        assert!(find_adapter_for_monitor(HMONITOR::default()).is_none());
        let ctx = D3dContext::new_for_monitor(None).expect("hardware or WARP D3D11 device");
        assert!(ctx.device.cast::<IDXGIDevice>().is_ok());
    }

    #[test]
    fn srv_cache_hits_on_same_texture_and_evicts_at_capacity() {
        use windows::Win32::Graphics::Direct3D11::{
            D3D11_BIND_SHADER_RESOURCE, D3D11_USAGE_DEFAULT,
        };

        let ctx = D3dContext::new().expect("D3D11 device");
        let make_tex = || {
            let desc = D3D11_TEXTURE2D_DESC {
                Width: 4,
                Height: 4,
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
            let mut tex = None;
            // SAFETY: Valid 4x4 BGRA8 shader-resource texture descriptor.
            unsafe { ctx.device.CreateTexture2D(&desc, None, Some(&mut tex)) }.expect("tex");
            tex.expect("non-null tex")
        };

        let t1 = make_tex();
        let t2 = make_tex();
        let t3 = make_tex();
        let mut cache = SrvCache::new(2);

        let s1a = cache.get_or_create(&ctx.device, &t1).expect("srv1");
        let s1b = cache.get_or_create(&ctx.device, &t1).expect("srv1 hit");
        assert_eq!(s1a.as_raw(), s1b.as_raw());
        assert_eq!(cache.len(), 1);

        let _ = cache.get_or_create(&ctx.device, &t2).expect("srv2");
        assert_eq!(cache.len(), 2);

        let _ = cache.get_or_create(&ctx.device, &t3).expect("srv3 evict");
        assert_eq!(cache.len(), 2);
    }

    #[test]
    fn trim_vram_succeeds_on_live_d3d_device() {
        let ctx = D3dContext::new().expect("D3D11 device");
        trim_vram(&ctx.device);
    }
}
