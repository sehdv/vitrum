//! Milestone 10 full showcase:
//! Combines `GlassEngine`, `GlassTheme`, `GlassScene`, multiple animated Liquid Glass UI
//! components, smooth preset transitions, cursor-reactive sheen, and telemetry verification.

use std::time::Duration;

use vitrum::components::{
    GlassDock, GlassGauge, GlassPillInput, GlassScene, GlassStatusBar, GlassTabStrip,
    GlassTitleBar, PointerEvent, StatusSlot, UiRect,
};
use vitrum::{GlassEngine, GlassPreset, GlassTheme, Hwnd, PowerPolicy, WindowStatus};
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

const CLASS_NAME: PCWSTR = w!("VitrumM10ShowcaseWindow");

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

    // SAFETY: Register showcase window class.
    unsafe {
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(wnd_proc),
            hInstance: hinstance.into(),
            lpszClassName: CLASS_NAME,
            ..Default::default()
        });
    }

    // SAFETY: Create DirectComposition host window without stealing focus from user apps.
    let win = OwnedWindow(unsafe {
        CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP,
            CLASS_NAME,
            w!("vitrum-m10-showcase"),
            WS_POPUP | WS_VISIBLE,
            180,
            140,
            720,
            420,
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
    let theme = GlassTheme::dark_frosted();
    let engine = GlassEngine::start(PowerPolicy::default());
    engine.attach(hwnd, theme.to_options());
    engine.set_vibrancy(theme.vibrancy);

    // Interactive Liquid Glass UI components synced to GPU lens slots via GlassScene.
    let mut title_bar = GlassTitleBar::new(UiRect::new(0.0, 0.0, 720.0, 36.0), 34.0);
    let mut tabs = GlassTabStrip::new(UiRect::new(16.0, 44.0, 520.0, 34.0), 3, 150.0);
    let mut status = GlassStatusBar::new(UiRect::new(16.0, 376.0, 688.0, 32.0));
    status.push_pill(StatusSlot::Left, 96.0);
    status.push_pill(StatusSlot::Center, 140.0);
    let mut input = GlassPillInput::new(UiRect::new(16.0, 96.0, 280.0, 38.0), 32);
    let mut dock = GlassDock::new(UiRect::new(160.0, 300.0, 400.0, 58.0), 4, 1.55);
    let mut gauge = GlassGauge::new(620.0, 140.0, 46.0, 0.0, 500.0, 285.0);
    let mut scene = GlassScene::new();

    // Simulate interactions so springs animate across real GPU frames.
    title_bar.on_pointer(PointerEvent::Move { x: 700.0, y: 18.0 });
    tabs.on_pointer(PointerEvent::Down { x: 240.0, y: 61.0 });
    status.on_pointer(PointerEvent::Move { x: 60.0, y: 392.0 });
    input.set_focused(true);
    input.push_char('v');
    dock.on_pointer(PointerEvent::Move { x: 340.0, y: 329.0 });

    let start = std::time::Instant::now();
    let mut transitioned = false;
    while start.elapsed() < Duration::from_secs(3) {
        let dt = 1.0 / 60.0;
        title_bar.step(dt);
        tabs.step(dt);
        status.step(dt);
        input.step(dt);
        dock.step(dt);
        gauge.step(dt);

        scene.clear();
        scene.push_lens(tabs.active_lens());
        scene.push_lens(input.lens());
        scene.push_lens(gauge.lens());
        if let Some(l) = dock.hover_lens() {
            scene.push_lens(l);
        }
        if let Some(l) = title_bar.hovered_lens() {
            scene.push_lens(l);
        }
        scene.sync_to_engine(&engine, hwnd);

        let m = engine.metrics();
        if m.frames_rendered >= 3 && !transitioned {
            engine.transition_preset(GlassPreset::Liquid);
            gauge.set_value(420.0);
            transitioned = true;
        }
        if m.frames_rendered >= 10 {
            break;
        }
        pump_messages();
        std::thread::sleep(Duration::from_millis(16));
    }

    let status_val = engine.status(hwnd);
    let reading = engine.backdrop_reading(hwnd);
    let palette = theme.palette_for(reading);
    let metrics = engine.metrics();

    println!(
        "M10 showcase: status={status_val:?} frames={} avg_us={:.0} contrast={:.2} luma={:.3}",
        metrics.frames_rendered, metrics.avg_frame_us, palette.contrast_ratio, reading.luma
    );

    if status_val != Some(WindowStatus::Running) || metrics.frames_rendered == 0 {
        return Err(format!(
            "M10 FAIL: expected Running with rendered frames, got status={status_val:?} metrics={metrics:?}"
        )
        .into());
    }

    engine.detach(hwnd);
    drop(engine);
    println!("M10 PASS: Full Vitrum Liquid Glass showcase rendered cleanly.");
    Ok(())
}
