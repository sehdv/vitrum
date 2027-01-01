//! Milestone 3 live verification:
//! Renders Vitrum's custom HLSL liquid & frosted glass shader with squircle corners,
//! soft drop shadow, and a spring-animated floating refractive lens over a vibrant backdrop.
//!
//! Hold one preset on screen (seconds default to 5, bounded to 1..=60):
//! `cargo run --example m3_glass_showcase -- fluted 10`

use std::ffi::c_void;
use std::time::{Duration, Instant};

use vitrum::{
    CaptureConfig, CornerStyle, DropShadow, GlassOptions, GlassPreset, GlassRenderer, GlassShape,
    Hwnd, LensSpec, LookParams, PresetRegistry, QualityTier,
};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateSolidBrush, DeleteObject, EndPaint, FillRect, PAINTSTRUCT, UpdateWindow,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetClientRect, MSG,
    PM_REMOVE, PeekMessageW, RegisterClassW, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOMOVE,
    SWP_NOSIZE, SetWindowPos, ShowWindow, TranslateMessage, WM_ERASEBKGND, WM_PAINT, WNDCLASSW,
    WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
    WS_VISIBLE,
};
use windows_core::{PCWSTR, w};

const BACKDROP_CLASS: PCWSTR = w!("VitrumM3Backdrop");
const GLASS_CLASS: PCWSTR = w!("VitrumM3Glass");

struct OwnedWindow(HWND);
impl Drop for OwnedWindow {
    fn drop(&mut self) {
        if !self.0.0.is_null() {
            // SAFETY: Owned window handle created on this thread.
            let _ = unsafe { DestroyWindow(self.0) };
        }
    }
}

unsafe extern "system" fn backdrop_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            // SAFETY: Standard Win32 WM_PAINT sequence painting colorful vertical stripes.
            unsafe {
                let hdc = BeginPaint(hwnd, &mut ps);
                let mut rc = RECT::default();
                let _ = GetClientRect(hwnd, &mut rc);
                let stripes = [
                    COLORREF(0x00_3A_25_E5), // crimson
                    COLORREF(0x00_25_A8_F5), // amber
                    COLORREF(0x00_55_D4_30), // emerald
                    COLORREF(0x00_F0_8A_20), // azure
                ];
                let w = (rc.right - rc.left) / stripes.len() as i32;
                for (i, &col) in stripes.iter().enumerate() {
                    let s = RECT {
                        left: rc.left + i as i32 * w,
                        top: rc.top,
                        right: if i + 1 == stripes.len() {
                            rc.right
                        } else {
                            rc.left + (i as i32 + 1) * w
                        },
                        bottom: rc.bottom,
                    };
                    let brush = CreateSolidBrush(col);
                    let _ = FillRect(hdc, &s, brush);
                    let _ = DeleteObject(brush.into());
                }
                let _ = EndPaint(hwnd, &ps);
            }
            LRESULT(0)
        }
        // SAFETY: Forward unhandled messages.
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

unsafe extern "system" fn glass_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: DirectComposition host window forwards standard messages.
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

fn pump_messages() {
    let mut msg = MSG::default();
    // SAFETY: Standard non-blocking Win32 message pump.
    unsafe {
        while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

/// Reads `[preset] [seconds]`: `None` without arguments, else the look and how long to hold it.
fn parse_args(args: &[String]) -> Result<Option<(LookParams, Duration)>, String> {
    let Some(name) = args.first() else {
        return Ok(None);
    };
    let registry = PresetRegistry::with_builtins();
    let Some(look) = registry.get(name) else {
        let names = registry.names().join(", ");
        return Err(format!("unknown preset '{name}', valid names: {names}"));
    };
    let secs = match args.get(1) {
        Some(text) => text
            .parse::<u64>()
            .map_err(|_| format!("seconds must be a whole number, got '{text}'"))?,
        None => 5,
    };
    Ok(Some((look, Duration::from_secs(secs.clamp(1, 60)))))
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    env_logger::init();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let held = match parse_args(&args) {
        Ok(held) => held,
        Err(message) => {
            eprintln!("{message}");
            std::process::exit(2);
        }
    };
    // SAFETY: Set DPI awareness before window creation.
    let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    // SAFETY: Retrieve current module handle.
    let hinstance = unsafe { GetModuleHandleW(None)? };

    // SAFETY: Register test window classes.
    unsafe {
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(backdrop_wnd_proc),
            hInstance: hinstance.into(),
            lpszClassName: BACKDROP_CLASS,
            ..Default::default()
        });
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(glass_wnd_proc),
            hInstance: hinstance.into(),
            lpszClassName: GLASS_CLASS,
            ..Default::default()
        });
    }

    let style = WS_POPUP | WS_VISIBLE;
    let backdrop_ex = WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
    let glass_ex = backdrop_ex | WS_EX_NOREDIRECTIONBITMAP;

    // SAFETY: Create owned test windows.
    let backdrop = OwnedWindow(unsafe {
        CreateWindowExW(
            backdrop_ex,
            BACKDROP_CLASS,
            w!("vitrum-m3-backdrop"),
            style,
            160,
            160,
            560,
            360,
            None,
            None,
            Some(hinstance.into()),
            None,
        )?
    });
    // SAFETY: Create DirectComposition glass window above backdrop.
    let glass_win = OwnedWindow(unsafe {
        CreateWindowExW(
            glass_ex,
            GLASS_CLASS,
            w!("vitrum-m3-glass"),
            style,
            200,
            200,
            480,
            280,
            None,
            None,
            Some(hinstance.into()),
            None,
        )?
    });

    // SAFETY: Show windows without activating and order glass above backdrop.
    unsafe {
        let _ = ShowWindow(backdrop.0, SW_SHOWNOACTIVATE);
        let _ = UpdateWindow(backdrop.0);
        let _ = ShowWindow(glass_win.0, SW_SHOWNOACTIVATE);
        let _ = SetWindowPos(
            glass_win.0,
            Some(HWND(std::ptr::null_mut::<c_void>())),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
    }

    for _ in 0..8 {
        pump_messages();
        std::thread::sleep(Duration::from_millis(16));
    }

    let hwnd = Hwnd::new(glass_win.0.0 as isize).expect("valid glass HWND");
    let options = GlassOptions {
        look: held.map_or_else(
            || LookParams::from_preset(GlassPreset::Liquid),
            |(look, _)| look,
        ),
        shape: GlassShape::RoundedRect {
            x: 24.0,
            y: 24.0,
            width: 432.0,
            height: 232.0,
            corner_radius_px: 28.0,
            corner_style: CornerStyle::Squircle(4.5),
        },
        shadow: DropShadow {
            opacity: 0.45,
            blur_px: 22.0,
            offset_y_px: 8.0,
        },
        cursor_sheen: 0.45,
        quality: QualityTier::Balanced,
    };

    let mut renderer = GlassRenderer::attach(hwnd, CaptureConfig::default(), options)?;
    renderer.set_lens(0, Some(LensSpec::capsule(48.0, 48.0, 120.0, 42.0)));
    renderer.set_cursor(Some([240.0, 140.0]));

    let mut presented = 0u32;
    let started = Instant::now();
    let mut i = 0u32;
    while held.map_or(i < 12, |(_, hold)| started.elapsed() < hold) {
        if i == 4 {
            if held.is_none() {
                renderer.set_preset(GlassPreset::Frosted);
            }
            renderer.set_lens(0, Some(LensSpec::capsule(260.0, 48.0, 140.0, 42.0)));
        } else if i == 8 && held.is_none() {
            renderer.set_preset(GlassPreset::LightFrost);
        }
        i = i.saturating_add(1);
        if renderer.render_frame(Some(Duration::from_secs(2)))? {
            presented += 1;
        }
        pump_messages();
        std::thread::sleep(Duration::from_millis(16));
    }

    let looks = if held.is_some() {
        args[0].as_str()
    } else {
        "liquid/frosted/light-frost"
    };
    println!(
        "M3 PASS: rendered {presented} {looks} glass frames with animated lens (mode={:?}).",
        renderer.mode()
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arguments_select_the_preset_and_bound_the_hold() {
        let parse = |args: &[&str]| {
            let args: Vec<String> = args.iter().map(|a| (*a).to_owned()).collect();
            parse_args(&args)
        };
        assert_eq!(parse(&[]), Ok(None));

        let fluted = LookParams::from_preset(GlassPreset::Fluted);
        for (args, secs) in [
            (&["fluted"][..], 5),
            (&["FLUTED", "0"], 1),
            (&["fluted", "1"], 1),
            (&["fluted", "60"], 60),
            (&["fluted", "61"], 60),
            (&["fluted", "18446744073709551615"], 60),
        ] {
            let held = Some((fluted, Duration::from_secs(secs)));
            assert_eq!(parse(args), Ok(held), "{args:?}");
        }

        for args in [
            &["nope"][..],
            &[""],
            &["fluted", "-1"],
            &["fluted", "2.5"],
            &["fluted", "abc"],
        ] {
            assert!(parse(args).is_err(), "{args:?}");
        }
        assert!(parse(&["nope"]).is_err_and(|m| m.contains("cross_reeded")));
    }
}
