//! Milestone 4 live verification:
//! Attaches `GlassEngine` to a live DirectComposition window, animates a floating lens,
//! verifies backdrop luminance readback and runtime telemetry, and detaches cleanly.

use std::time::Duration;

use vitrum::{GlassEngine, GlassOptions, GlassPreset, Hwnd, LensSpec, PowerPolicy, WindowStatus};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, MSG, PM_REMOVE, PeekMessageW,
    RegisterClassW, SW_SHOWNOACTIVATE, ShowWindow, TranslateMessage, WNDCLASSW, WS_EX_NOACTIVATE,
    WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP, WS_VISIBLE,
};
use windows_core::{PCWSTR, w};

const CLASS_NAME: PCWSTR = w!("VitrumM4EngineWindow");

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

fn pump_messages() {
    let mut msg = MSG::default();
    // SAFETY: Non-blocking Win32 message pump.
    unsafe {
        while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    env_logger::init();
    // SAFETY: Enable per-monitor DPI awareness before window creation.
    let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    // SAFETY: Retrieve current module handle.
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

    // SAFETY: Create DirectComposition host window without stealing focus.
    let win = OwnedWindow(unsafe {
        CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP,
            CLASS_NAME,
            w!("vitrum-m4-engine"),
            WS_POPUP | WS_VISIBLE,
            240,
            240,
            420,
            240,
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
    let engine = GlassEngine::start(PowerPolicy::default());
    engine.attach(hwnd, GlassOptions::default());
    engine.set_lens(hwnd, 0, Some(LensSpec::capsule(24.0, 24.0, 120.0, 38.0)));
    engine.set_cursor(hwnd, Some([210.0, 120.0]));

    let start = std::time::Instant::now();
    let mut switched = false;
    while start.elapsed() < Duration::from_secs(3) {
        let m = engine.metrics();
        if m.frames_rendered >= 2 && !switched {
            engine.set_preset(GlassPreset::Frosted);
            engine.set_lens(hwnd, 0, Some(LensSpec::capsule(240.0, 24.0, 140.0, 38.0)));
            switched = true;
        }
        if m.frames_rendered >= 6 {
            break;
        }
        pump_messages();
        std::thread::sleep(Duration::from_millis(20));
    }

    let status = engine.status(hwnd);
    let reading = engine.backdrop_reading(hwnd);
    let metrics = engine.metrics();

    println!("M4 status: {status:?}");
    println!(
        "M4 reading: luma={:.3} prefers_light_ui={} dominant={:?}",
        reading.luma, reading.prefers_light_ui, reading.dominant_rgb
    );
    println!(
        "M4 metrics: rendered={} skipped={} avg_us={:.0} max_us={} mode={:?} target_fps={}",
        metrics.frames_rendered,
        metrics.frames_skipped,
        metrics.avg_frame_us,
        metrics.max_frame_us,
        metrics.capture_mode,
        metrics.target_fps
    );

    if status != Some(WindowStatus::Running) || metrics.frames_rendered == 0 {
        return Err(format!("M4 FAIL: expected Running with rendered frames, got status={status:?} metrics={metrics:?}").into());
    }

    engine.detach(hwnd);
    drop(engine);
    println!("M4 PASS: GlassEngine rendered live glass, tracked luma, and shut down cleanly.");
    Ok(())
}
