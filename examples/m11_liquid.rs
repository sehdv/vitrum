//! Milestone 11 liquid shapes: merging lenses, shaped corners, a frost gradient
//! and the presence spring, one scene after the other.
//!
//! `--scene <name>` shows only that scene and holds its end state for 10 s.

use std::time::{Duration, Instant};

use vitrum::{
    FrostFade, GlassEngine, GlassTheme, Hwnd, LensSpec, LiquidParams, LookParams, PowerPolicy,
    WindowStatus,
};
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

const CLASS_NAME: PCWSTR = w!("VitrumM11LiquidWindow");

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

const SCENES: [&str; 5] = ["merge", "corners", "frost", "fade-out", "fade-in"];
const SCENE_SECS: f32 = 3.0;
const HOLD_SECS: f32 = 10.0;
/// A fade starts this late, so that its start state is on screen first.
const FADE_LEAD_SECS: f32 = 0.5;

/// Puts two lenses of `width x height` side by side, `distance` px between their centres.
fn lens_pair(
    engine: &GlassEngine,
    hwnd: Hwnd,
    distance: f32,
    width: f32,
    height: f32,
    radius: f32,
) {
    for (slot, side) in [(0, -0.5), (1, 0.5)] {
        let x = 450.0 + side * distance - width / 2.0;
        let mut lens = LensSpec::capsule(x, 300.0 - height / 2.0, width, height);
        lens.corner_radius = radius;
        engine.set_lens(hwnd, slot, Some(lens));
    }
}

/// Draws `scene` as it is `t` seconds after its start. `solo` keeps the end state.
fn show(engine: &GlassEngine, hwnd: Hwnd, look: LookParams, scene: &str, t: f32, solo: bool) {
    let mut liquid = LiquidParams::default();
    let mut look = look;
    match scene {
        "merge" => {
            liquid.merge_px = 40.0;
            let phase = 2.0 * t / SCENE_SECS;
            // Together and apart again; alone it stays joined.
            let joined = if solo {
                phase.min(1.0)
            } else {
                1.0 - (1.0 - phase).abs()
            };
            lens_pair(engine, hwnd, 360.0 - 190.0 * joined, 160.0, 160.0, 80.0);
        }
        "corners" => {
            liquid.corner_radii = Some([80.0, 12.0, 80.0, 12.0]);
            liquid.lens_corner_power = 5.0;
            lens_pair(engine, hwnd, 400.0, 260.0, 180.0, 70.0);
        }
        "frost" => {
            liquid.frost_fade = Some(FrostFade {
                start: [0.5, 0.0],
                end: [0.5, 1.0],
            });
            // The preset's own frost is too faint to show the gradient.
            look.frost = 0.72;
        }
        "fade-out" if t >= FADE_LEAD_SECS => liquid.presence = 0.0,
        "fade-in" if t < FADE_LEAD_SECS => liquid.presence = 0.0,
        _ => {}
    }
    engine.set_look(look);
    engine.set_liquid(hwnd, liquid);
}

/// The scenes to play, and whether one was asked for by name.
fn parse_args(args: &[String]) -> Option<(&'static [&'static str], bool)> {
    match args {
        [] => Some((&SCENES, false)),
        [flag, name] if flag == "--scene" => {
            let i = SCENES.iter().position(|s| s == name)?;
            Some((&SCENES[i..=i], true))
        }
        _ => None,
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    env_logger::init();
    let args: Vec<String> = std::env::args_os()
        .skip(1)
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    let Some((scenes, solo)) = parse_args(&args) else {
        eprintln!("usage: m11_liquid [--scene {}]", SCENES.join("|"));
        std::process::exit(2);
    };
    // SAFETY: Enable per-monitor DPI awareness before window creation.
    let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    // SAFETY: Retrieve current module handle.
    let hinstance = unsafe { GetModuleHandleW(None)? };

    // SAFETY: Register window class.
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
            w!("vitrum-m11-liquid"),
            WS_POPUP | WS_VISIBLE,
            180,
            140,
            900,
            600,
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
    let theme = GlassTheme::dark_liquid();
    let engine = GlassEngine::start(PowerPolicy::default());
    engine.attach(hwnd, theme.to_options());
    engine.set_vibrancy(theme.vibrancy);
    // Before the first frame, where presence snaps to the first scene's start state.
    show(&engine, hwnd, theme.look, scenes[0], 0.0, solo);
    let attached = Instant::now();
    while engine.metrics().frames_rendered == 0 && attached.elapsed() < Duration::from_secs(3) {
        pump_messages();
        std::thread::sleep(Duration::from_millis(16));
    }

    let secs = SCENE_SECS + if solo { HOLD_SECS } else { 0.0 };
    for &scene in scenes {
        println!("M11 scene: {scene}");
        engine.set_lens(hwnd, 0, None);
        engine.set_lens(hwnd, 1, None);
        let start = Instant::now();
        while start.elapsed().as_secs_f32() < secs {
            let t = start.elapsed().as_secs_f32();
            show(&engine, hwnd, theme.look, scene, t, solo);
            pump_messages();
            std::thread::sleep(Duration::from_millis(16));
        }
    }

    let status = engine.status(hwnd);
    let metrics = engine.metrics();
    if status != Some(WindowStatus::Running) || metrics.frames_rendered == 0 {
        return Err(format!(
            "M11 FAIL: expected Running with rendered frames, got status={status:?} metrics={metrics:?}"
        )
        .into());
    }

    engine.detach(hwnd);
    drop(engine);
    println!("M11 PASS: liquid shapes rendered.");
    Ok(())
}
