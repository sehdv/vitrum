//! HLSL runtime compilation and D3D11 pipeline helpers.

use std::collections::HashMap;
use std::ffi::{CString, c_void};
use std::sync::{Arc, OnceLock, RwLock};

use windows::Win32::Graphics::Direct3D::Fxc::{D3DCOMPILE_OPTIMIZATION_LEVEL3, D3DCompile};
use windows::Win32::Graphics::Direct3D::ID3DBlob;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_CONSTANT_BUFFER, D3D11_BUFFER_DESC, D3D11_COMPARISON_NEVER, D3D11_CPU_ACCESS_WRITE,
    D3D11_FILTER_MIN_MAG_MIP_LINEAR, D3D11_MAP_WRITE_DISCARD, D3D11_MAPPED_SUBRESOURCE,
    D3D11_SAMPLER_DESC, D3D11_TEXTURE_ADDRESS_CLAMP, D3D11_USAGE_DYNAMIC, ID3D11Buffer,
    ID3D11Device, ID3D11DeviceContext, ID3D11PixelShader, ID3D11SamplerState, ID3D11VertexShader,
};
use windows_core::PCSTR;

pub(crate) use crate::hlsl_sources::FULLSCREEN_VS_HLSL;
use crate::hlsl_sources::{BLIT_PS_HLSL, KAWASE_HLSL, VITRUM_GLASS_PS_HLSL};
use crate::types::CaptureError;

#[derive(Hash, PartialEq, Eq)]
struct ShaderCacheKey {
    source_hash: u64,
    source_len: usize,
    entry: String,
    target: String,
}

fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

fn dxbc_cache() -> &'static RwLock<HashMap<ShaderCacheKey, Arc<[u8]>>> {
    static CACHE: OnceLock<RwLock<HashMap<ShaderCacheKey, Arc<[u8]>>>> = OnceLock::new();
    CACHE.get_or_init(|| RwLock::new(HashMap::new()))
}

#[cfg(vitrum_precompiled_shaders)]
fn lookup_precompiled(source: &str, entry: &str, target: &str) -> Option<&'static [u8]> {
    match (entry, target) {
        ("vs_main", "vs_5_0") if source == FULLSCREEN_VS_HLSL => {
            Some(include_bytes!(concat!(env!("OUT_DIR"), "/vs_main.dxbc")))
        }
        ("ps_down", "ps_5_0") if source == KAWASE_HLSL => {
            Some(include_bytes!(concat!(env!("OUT_DIR"), "/ps_down.dxbc")))
        }
        ("ps_up", "ps_5_0") if source == KAWASE_HLSL => {
            Some(include_bytes!(concat!(env!("OUT_DIR"), "/ps_up.dxbc")))
        }
        ("ps_blit", "ps_5_0") if source == BLIT_PS_HLSL => {
            Some(include_bytes!(concat!(env!("OUT_DIR"), "/ps_blit.dxbc")))
        }
        ("ps_glass", "ps_5_0") if source == VITRUM_GLASS_PS_HLSL => {
            Some(include_bytes!(concat!(env!("OUT_DIR"), "/ps_glass.dxbc")))
        }
        _ => None,
    }
}

#[cfg(not(vitrum_precompiled_shaders))]
fn lookup_precompiled(_source: &str, _entry: &str, _target: &str) -> Option<&'static [u8]> {
    None
}

/// Compiles an HLSL shader entry point into DXBC bytecode, preferring build-time precompiled
/// bytecode and caching any dynamically compiled shaders per process.
pub(crate) fn compile_hlsl(
    source: &str,
    entry: &str,
    target: &str,
) -> Result<Arc<[u8]>, CaptureError> {
    let key = ShaderCacheKey {
        source_hash: fnv1a_64(source.as_bytes()),
        source_len: source.len(),
        entry: entry.to_string(),
        target: target.to_string(),
    };
    if let Ok(guard) = dxbc_cache().read()
        && let Some(hit) = guard.get(&key)
    {
        return Ok(Arc::clone(hit));
    }
    if let Some(precompiled) = lookup_precompiled(source, entry, target) {
        let bytes: Arc<[u8]> = Arc::from(precompiled);
        if let Ok(mut guard) = dxbc_cache().write() {
            let stored = guard.entry(key).or_insert_with(|| Arc::clone(&bytes));
            return Ok(Arc::clone(stored));
        }
        return Ok(bytes);
    }

    let entry_c =
        CString::new(entry).map_err(|_| CaptureError::Unsupported("shader entry contains NUL"))?;
    let target_c = CString::new(target)
        .map_err(|_| CaptureError::Unsupported("shader target contains NUL"))?;

    let mut code: Option<ID3DBlob> = None;
    let mut errors: Option<ID3DBlob> = None;

    // SAFETY: `source` bytes and NUL-terminated `entry_c`/`target_c` stay alive for the call;
    // `code` and `errors` are valid local Option out-slots.
    let hr = unsafe {
        D3DCompile(
            source.as_ptr().cast::<c_void>(),
            source.len(),
            PCSTR::null(),
            None,
            None,
            PCSTR(entry_c.as_ptr().cast::<u8>()),
            PCSTR(target_c.as_ptr().cast::<u8>()),
            D3DCOMPILE_OPTIMIZATION_LEVEL3,
            0,
            &mut code,
            Some(&mut errors),
        )
    };

    if let Err(err) = hr {
        if let Some(err_blob) = errors {
            // SAFETY: `err_blob` is a valid non-null ID3DBlob containing UTF-8/ASCII text.
            let msg = unsafe {
                let ptr = err_blob.GetBufferPointer().cast::<u8>();
                let len = err_blob.GetBufferSize();
                if !ptr.is_null() && len > 0 {
                    String::from_utf8_lossy(std::slice::from_raw_parts(ptr, len)).into_owned()
                } else {
                    String::new()
                }
            };
            log::error!("HLSL compile error ({entry}/{target}): {msg}");
        }
        return Err(CaptureError::win("D3DCompile", err));
    }

    let blob = code.ok_or(CaptureError::Unsupported("D3DCompile returned null blob"))?;
    // SAFETY: `blob` is a valid ID3DBlob returned by D3DCompile.
    let bytes: Arc<[u8]> = unsafe {
        let ptr = blob.GetBufferPointer().cast::<u8>();
        let len = blob.GetBufferSize();
        if ptr.is_null() || len == 0 {
            return Err(CaptureError::Unsupported("D3DCompile returned empty blob"));
        }
        Arc::from(std::slice::from_raw_parts(ptr, len))
    };
    if let Ok(mut guard) = dxbc_cache().write() {
        let stored = guard.entry(key).or_insert_with(|| Arc::clone(&bytes));
        return Ok(Arc::clone(stored));
    }
    Ok(bytes)
}

/// Compiles and creates a D3D11 vertex shader.
pub(crate) fn create_vertex_shader(
    device: &ID3D11Device,
    source: &str,
    entry: &str,
) -> Result<ID3D11VertexShader, CaptureError> {
    let bytecode = compile_hlsl(source, entry, "vs_5_0")?;
    let mut shader = None;
    // SAFETY: `bytecode` is valid DXBC produced by D3DCompile.
    unsafe { device.CreateVertexShader(&bytecode, None, Some(&mut shader)) }
        .map_err(|e| CaptureError::win("CreateVertexShader", e))?;
    shader.ok_or(CaptureError::Unsupported(
        "CreateVertexShader returned null",
    ))
}

/// Compiles and creates a D3D11 pixel shader.
pub(crate) fn create_pixel_shader(
    device: &ID3D11Device,
    source: &str,
    entry: &str,
) -> Result<ID3D11PixelShader, CaptureError> {
    let bytecode = compile_hlsl(source, entry, "ps_5_0")?;
    let mut shader = None;
    // SAFETY: `bytecode` is valid DXBC produced by D3DCompile.
    unsafe { device.CreatePixelShader(&bytecode, None, Some(&mut shader)) }
        .map_err(|e| CaptureError::win("CreatePixelShader", e))?;
    shader.ok_or(CaptureError::Unsupported("CreatePixelShader returned null"))
}

/// Creates a bilinear clamp-to-edge sampler suitable for blur and refraction passes.
pub(crate) fn create_linear_clamp_sampler(
    device: &ID3D11Device,
) -> Result<ID3D11SamplerState, CaptureError> {
    let desc = D3D11_SAMPLER_DESC {
        Filter: D3D11_FILTER_MIN_MAG_MIP_LINEAR,
        AddressU: D3D11_TEXTURE_ADDRESS_CLAMP,
        AddressV: D3D11_TEXTURE_ADDRESS_CLAMP,
        AddressW: D3D11_TEXTURE_ADDRESS_CLAMP,
        ComparisonFunc: D3D11_COMPARISON_NEVER,
        MaxLOD: f32::MAX,
        ..Default::default()
    };
    let mut sampler = None;
    // SAFETY: `desc` is a valid sampler descriptor and `sampler` is a valid out-slot.
    unsafe { device.CreateSamplerState(&desc, Some(&mut sampler)) }
        .map_err(|e| CaptureError::win("CreateSamplerState", e))?;
    sampler.ok_or(CaptureError::Unsupported(
        "CreateSamplerState returned null",
    ))
}

/// Creates a dynamic constant buffer sized for `T` (must be a multiple of 16 bytes).
pub(crate) fn create_constant_buffer<T>(
    device: &ID3D11Device,
) -> Result<ID3D11Buffer, CaptureError> {
    let size = std::mem::size_of::<T>();
    debug_assert!(size > 0 && size.is_multiple_of(16));
    let desc = D3D11_BUFFER_DESC {
        ByteWidth: size as u32,
        Usage: D3D11_USAGE_DYNAMIC,
        BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
        CPUAccessFlags: D3D11_CPU_ACCESS_WRITE.0 as u32,
        ..Default::default()
    };
    let mut buffer = None;
    // SAFETY: `desc` is valid for a dynamic constant buffer.
    unsafe { device.CreateBuffer(&desc, None, Some(&mut buffer)) }
        .map_err(|e| CaptureError::win("CreateBuffer(cbuffer)", e))?;
    buffer.ok_or(CaptureError::Unsupported("CreateBuffer returned null"))
}

/// Uploads `value` into a dynamic constant buffer via `D3D11_MAP_WRITE_DISCARD`.
pub(crate) fn update_constant_buffer<T: Copy>(
    context: &ID3D11DeviceContext,
    buffer: &ID3D11Buffer,
    value: &T,
) -> Result<(), CaptureError> {
    let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
    // SAFETY: `buffer` was created with `D3D11_USAGE_DYNAMIC` and `D3D11_CPU_ACCESS_WRITE`.
    unsafe {
        context
            .Map(buffer, 0, D3D11_MAP_WRITE_DISCARD, 0, Some(&mut mapped))
            .map_err(|e| CaptureError::win("Map(cbuffer)", e))?;
    }
    if !mapped.pData.is_null() {
        // SAFETY: `mapped.pData` points to at least `size_of::<T>()` writable bytes.
        unsafe {
            std::ptr::copy_nonoverlapping(
                (value as *const T).cast::<u8>(),
                mapped.pData.cast::<u8>(),
                std::mem::size_of::<T>(),
            );
        }
    }
    // SAFETY: `buffer` subresource 0 was mapped immediately above.
    unsafe { context.Unmap(buffer, 0) };
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fullscreen_vertex_shader_compiles_cleanly() {
        let a = compile_hlsl(FULLSCREEN_VS_HLSL, "vs_main", "vs_5_0")
            .expect("fullscreen VS should compile");
        assert!(!a.is_empty());
    }

    #[test]
    fn dxbc_cache_returns_same_arc_on_repeat_compile() {
        let a = compile_hlsl(FULLSCREEN_VS_HLSL, "vs_main", "vs_5_0").expect("first compile");
        let b = compile_hlsl(FULLSCREEN_VS_HLSL, "vs_main", "vs_5_0").expect("cached compile");
        assert!(Arc::ptr_eq(&a, &b));
    }

    #[test]
    fn precompiled_shaders_match_builtin_entrypoints() {
        assert!(lookup_precompiled(VITRUM_GLASS_PS_HLSL, "ps_glass", "ps_5_0").is_some());
        let glass = compile_hlsl(VITRUM_GLASS_PS_HLSL, "ps_glass", "ps_5_0").expect("glass DXBC");
        assert!(glass.len() > 64);
    }

    #[test]
    fn invalid_hlsl_returns_error() {
        let err = compile_hlsl("this is not valid hlsl;", "ps_main", "ps_5_0");
        assert!(err.is_err());
    }

    #[test]
    fn d3d11_pipeline_helpers_create_shaders_sampler_and_cbuffer() {
        #[repr(C)]
        #[derive(Clone, Copy)]
        struct TestConstants {
            v: [f32; 4],
        }

        let ctx = crate::d3d::D3dContext::new().expect("D3D11 device");
        let _vs =
            create_vertex_shader(&ctx.device, FULLSCREEN_VS_HLSL, "vs_main").expect("create VS");
        let _ps = create_pixel_shader(
            &ctx.device,
            "float4 ps_main() : SV_Target { return float4(1, 0, 0, 1); }",
            "ps_main",
        )
        .expect("create PS");
        let _sampler = create_linear_clamp_sampler(&ctx.device).expect("create sampler");
        let cb = create_constant_buffer::<TestConstants>(&ctx.device).expect("create cbuffer");
        update_constant_buffer(&ctx.context, &cb, &TestConstants { v: [1.0; 4] })
            .expect("update cbuffer");
    }
}
