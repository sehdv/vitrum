//! Milestone 12 glass effects: soap film, water light, moving grain and all three
//! together, one scene after the other.
//!
//! `--scene <name>` shows only that scene and holds its end state for 10 s.

use std::time::{Duration, Instant};

use vitrum::{GlassEffects, GlassEngine, GlassTheme, Hwnd, LookParams, PowerPolicy, WindowStatus};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, IsWindow, MSG, PM_REMOVE,
    PeekMessageW, RegisterClassW, SW_SHOWNOACTIVATE, ShowWindow, TranslateMessage, WNDCLASSW,
    WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
    WS_VISIBLE,
};
use windows_core::{PCWSTR, w};

const CLASS_NAME: PCWSTR = w!("VitrumM12EffectsWindow");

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

const SCENES: [&str; 4] = ["film", "water", "grain", "all"];
const SCENE_SECS: f32 = 4.0;
const HOLD_SECS: f32 = 10.0;

/// Sets the effects and the look of `scene`; they then move by themselves.
fn show(engine: &GlassEngine, hwnd: Hwnd, look: LookParams, scene: &str) {
    let film = GlassEffects::SOAP_FILM.moving(1.0);
    let water = GlassEffects::POOL.moving(1.0);
    let effects = match scene {
        "film" => film,
        "water" => water,
        "grain" => GlassEffects::FILM_GRAIN,
        _ => GlassEffects {
            caustics: water.caustics,
            grain_motion: true,
            ..film
        },
    };
    let mut look = look;
    if effects.grain_motion {
        // The preset has no grain of its own, so none would be seen to move.
        look.grain = 0.08;
    }
    engine.set_look(look);
    engine.set_effects(hwnd, effects);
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
        eprintln!("usage: m12_effects [--scene {}]", SCENES.join("|"));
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
            w!("vitrum-m12-effects"),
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
    // Before the first frame, so that it already shows the first scene.
    show(&engine, hwnd, theme.look, scenes[0]);
    // A closed window ends the run; that is not a failure.
    // SAFETY: `IsWindow` accepts any HWND value.
    let open = || unsafe { IsWindow(Some(win.0)) }.as_bool();
    let attached = Instant::now();
    while open()
        && engine.metrics().frames_rendered == 0
        && attached.elapsed() < Duration::from_secs(3)
    {
        pump_messages();
        std::thread::sleep(Duration::from_millis(16));
    }

    let secs = SCENE_SECS + if solo { HOLD_SECS } else { 0.0 };
    for &scene in scenes {
        if !open() {
            break;
        }
        println!("M12 scene: {scene}");
        show(&engine, hwnd, theme.look, scene);
        let start = Instant::now();
        while open() && start.elapsed().as_secs_f32() < secs {
            pump_messages();
            std::thread::sleep(Duration::from_millis(16));
        }
    }

    if !open() {
        engine.detach(hwnd);
        return Ok(());
    }

    let status = engine.status(hwnd);
    let metrics = engine.metrics();
    if status != Some(WindowStatus::Running) || metrics.frames_rendered == 0 {
        return Err(format!(
            "M12 FAIL: expected Running with rendered frames, got status={status:?} metrics={metrics:?}"
        )
        .into());
    }

    engine.detach(hwnd);
    drop(engine);
    println!("M12 PASS: glass effects rendered.");
    Ok(())
}
