//! Live GPU frame-time benchmark for `vitrum`'s full WGC -> Dual-Kawase blur -> HLSL glass ->
//! DirectComposition pipeline across `Performance`, `Balanced`, and `Ultra` quality tiers.
//! An optional first argument names the built-in preset to measure (default: Frosted).

use std::time::{Duration, Instant};

use vitrum::{
    CaptureConfig, GlassOptions, GlassPreset, GlassRenderer, Hwnd, LensSpec, LookParams,
    PresetRegistry, QualityTier,
};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, RegisterClassW, SW_SHOWNOACTIVATE, ShowWindow,
    WNDCLASSW, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_POPUP, WS_VISIBLE,
};
use windows_core::{PCWSTR, w};

const CLASS_NAME: PCWSTR = w!("VitrumBenchWindow");

struct OwnedWindow(HWND);
impl Drop for OwnedWindow {
    fn drop(&mut self) {
        if !self.0.0.is_null() {
            // SAFETY: Owned window created on this thread.
            let _ = unsafe { DestroyWindow(self.0) };
        }
    }
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: Forward standard Win32 messages.
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

fn bench_tier(
    renderer: &mut GlassRenderer,
    look: LookParams,
    tier: QualityTier,
    label: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    let options = GlassOptions {
        look,
        quality: tier,
        ..Default::default()
    };
    renderer.set_options(options);
    let _ = renderer.render_frame(None)?;

    let mut samples_us = Vec::with_capacity(60);
    for i in 0..60 {
        renderer.set_cursor(Some([200.0 + i as f32 * 4.0, 300.0]));
        let t0 = Instant::now();
        let _ = renderer.render_frame(None)?;
        samples_us.push(t0.elapsed().as_micros() as u64);
    }

    samples_us.sort_unstable();
    let p50 = samples_us[samples_us.len() / 2];
    let p95 = samples_us[(samples_us.len() * 95) / 100];
    let mean = samples_us.iter().sum::<u64>() as f64 / samples_us.len() as f64;
    let max_fps = if mean > 0.0 { 1_000_000.0 / mean } else { 0.0 };
    std::thread::sleep(Duration::from_millis(5));
    let gpu = renderer
        .poll_gpu_us()
        .map(|v| format!("{v:.0} us"))
        .unwrap_or_else(|| "pending".into());
    println!(
        "  [{label:<11}] p50={p50} us | p95={p95} us | mean={mean:.0} us ({max_fps:.0} FPS headroom) | gpu={gpu}"
    );
    Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Resolved first, so an unknown name fails before any window or D3D setup.
    let (name, look) = match std::env::args_os().nth(1) {
        None => (
            "Frosted".to_owned(),
            LookParams::from_preset(GlassPreset::Frosted),
        ),
        Some(arg) => {
            let name = arg.to_string_lossy().trim().to_ascii_lowercase();
            let registry = PresetRegistry::with_builtins();
            let Some(look) = registry.get(&name) else {
                eprintln!(
                    "unknown preset {arg:?}; valid names: {}",
                    registry.names().join(", ")
                );
                std::process::exit(2);
            };
            (name, look)
        }
    };

    // SAFETY: Enable per-monitor DPI awareness.
    let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    // SAFETY: Retrieve current process module handle.
    let hinstance = unsafe { GetModuleHandleW(None)? };

    // SAFETY: Register popup window class.
    unsafe {
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(wnd_proc),
            hInstance: hinstance.into(),
            lpszClassName: CLASS_NAME,
            ..Default::default()
        });
    }

    // SAFETY: Create a 1280x720 DirectComposition window without stealing focus.
    let win = OwnedWindow(unsafe {
        CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP,
            CLASS_NAME,
            w!("vitrum-bench"),
            WS_POPUP | WS_VISIBLE,
            120,
            120,
            1280,
            720,
            None,
            None,
            Some(hinstance.into()),
            None,
        )?
    });
    // SAFETY: Show without activating.
    unsafe {
        let _ = ShowWindow(win.0, SW_SHOWNOACTIVATE);
    }

    let hwnd = Hwnd::new(win.0.0 as isize).expect("valid HWND");
    let t_attach = Instant::now();
    let mut renderer =
        GlassRenderer::attach(hwnd, CaptureConfig::default(), GlassOptions::default())?;
    let attach_ms = t_attach.elapsed().as_secs_f64() * 1000.0;

    renderer.set_lens(0, Some(LensSpec::capsule(40.0, 40.0, 160.0, 44.0)));
    renderer.set_lens(1, Some(LensSpec::capsule(240.0, 40.0, 160.0, 44.0)));
    let _ = renderer.render_frame(Some(Duration::from_secs(2)))?;

    println!(
        "Vitrum 1280x720 {name} + 2 Lenses Benchmark (mode={:?}, attach={attach_ms:.1} ms):",
        renderer.mode()
    );
    bench_tier(&mut renderer, look, QualityTier::Performance, "Performance")?;
    bench_tier(&mut renderer, look, QualityTier::Balanced, "Balanced")?;
    bench_tier(&mut renderer, look, QualityTier::Ultra, "Ultra")?;
    Ok(())
}
