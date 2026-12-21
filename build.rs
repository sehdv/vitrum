use std::env;
use std::ffi::{CString, c_void};
use std::fs;
use std::path::Path;

include!("src/hlsl_sources.rs");

fn compile_to_file(source: &str, entry: &str, target: &str, out_path: &Path) -> bool {
    use windows::Win32::Graphics::Direct3D::Fxc::{D3DCOMPILE_OPTIMIZATION_LEVEL3, D3DCompile};
    use windows::Win32::Graphics::Direct3D::ID3DBlob;
    use windows::core::PCSTR;

    let Ok(entry_c) = CString::new(entry) else {
        return false;
    };
    let Ok(target_c) = CString::new(target) else {
        return false;
    };

    let mut code: Option<ID3DBlob> = None;
    let mut errors: Option<ID3DBlob> = None;

    // SAFETY: `source` and NUL-terminated C strings remain valid for `D3DCompile`.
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
    if hr.is_err() {
        return false;
    }
    let Some(blob) = code else {
        return false;
    };
    // SAFETY: `blob` is a valid non-null ID3DBlob produced by D3DCompile.
    let bytes = unsafe {
        let ptr = blob.GetBufferPointer().cast::<u8>();
        let len = blob.GetBufferSize();
        if ptr.is_null() || len == 0 {
            return false;
        }
        std::slice::from_raw_parts(ptr, len)
    };
    fs::write(out_path, bytes).is_ok()
}

fn main() {
    println!("cargo::rerun-if-changed=src/hlsl_sources.rs");
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rustc-check-cfg=cfg(vitrum_precompiled_shaders)");

    let out_dir = match env::var_os("OUT_DIR") {
        Some(dir) => dir,
        None => return,
    };
    let out_dir = Path::new(&out_dir);

    let specs = [
        (FULLSCREEN_VS_HLSL, "vs_main", "vs_5_0", "vs_main.dxbc"),
        (KAWASE_HLSL, "ps_down", "ps_5_0", "ps_down.dxbc"),
        (KAWASE_HLSL, "ps_up", "ps_5_0", "ps_up.dxbc"),
        (BLIT_PS_HLSL, "ps_blit", "ps_5_0", "ps_blit.dxbc"),
        (VITRUM_GLASS_PS_HLSL, "ps_glass", "ps_5_0", "ps_glass.dxbc"),
    ];

    let all_ok = specs.iter().all(|&(src, entry, target, file)| {
        compile_to_file(src, entry, target, &out_dir.join(file))
    });

    if all_ok {
        println!("cargo::rustc-cfg=vitrum_precompiled_shaders");
    }
}
