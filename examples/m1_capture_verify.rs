//! Milestone 1 live verification:
//! Paints a split RED | GREEN backdrop window behind a solid BLUE foreground window,
//! captures the monitor with the BLUE window excluded, and asserts the captured pixels
//! at the BLUE window's screen rect see RED on the left half and GREEN on the right half.

use std::ffi::c_void;
use std::time::Duration;

use vitrum::{CaptureConfig, Hwnd, MonitorCapture, ScreenRect, split_horizontal_bgra_stats};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateSolidBrush, DeleteObject, EndPaint, FillRect, PAINTSTRUCT, UpdateWindow,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetWindowRect, MSG,
    PM_REMOVE, PeekMessageW, RegisterClassW, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOMOVE,
    SWP_NOSIZE, SetWindowPos, ShowWindow, TranslateMessage, WM_ERASEBKGND, WM_PAINT, WNDCLASSW,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP, WS_VISIBLE,
};
use windows_core::{PCWSTR, w};

const BACKDROP_CLASS: PCWSTR = w!("VitrumM1Backdrop");
const FOREGROUND_CLASS: PCWSTR = w!("VitrumM1Foreground");

// Win32 COLORREF is 0x00BBGGRR.
const RED_COLOR: COLORREF = COLORREF(0x00_1E_1E_EB); // RGB(235, 30, 30)
const GREEN_COLOR: COLORREF = COLORREF(0x00_28_DC_1E); // RGB(30, 220, 40)
const BLUE_COLOR: COLORREF = COLORREF(0x00_F0_3C_14); // RGB(20, 60, 240)

struct OwnedWindow(HWND);

impl Drop for OwnedWindow {
    fn drop(&mut self) {
        if !self.0.0.is_null() {
            // SAFETY: `self.0` is an owned HWND created on this thread.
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
            // SAFETY: Standard Win32 WM_PAINT BeginPaint / FillRect / EndPaint sequence.
            unsafe {
                let hdc = BeginPaint(hwnd, &mut ps);
                let mut rc = RECT::default();
                let _ = windows::Win32::UI::WindowsAndMessaging::GetClientRect(hwnd, &mut rc);
                let mid = (rc.left + rc.right) / 2;
                let left = RECT {
                    left: rc.left,
                    top: rc.top,
                    right: mid,
                    bottom: rc.bottom,
                };
                let right = RECT {
                    left: mid,
                    top: rc.top,
                    right: rc.right,
                    bottom: rc.bottom,
                };
                let red_brush = CreateSolidBrush(RED_COLOR);
                let green_brush = CreateSolidBrush(GREEN_COLOR);
                let _ = FillRect(hdc, &left, red_brush);
                let _ = FillRect(hdc, &right, green_brush);
                let _ = DeleteObject(red_brush.into());
                let _ = DeleteObject(green_brush.into());
                let _ = EndPaint(hwnd, &ps);
            }
            LRESULT(0)
        }
        // SAFETY: Unhandled messages are forwarded to DefWindowProcW.
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

unsafe extern "system" fn foreground_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            // SAFETY: Standard Win32 WM_PAINT BeginPaint / FillRect / EndPaint sequence.
            unsafe {
                let hdc = BeginPaint(hwnd, &mut ps);
                let mut rc = RECT::default();
                let _ = windows::Win32::UI::WindowsAndMessaging::GetClientRect(hwnd, &mut rc);
                let blue_brush = CreateSolidBrush(BLUE_COLOR);
                let _ = FillRect(hdc, &rc, blue_brush);
                let _ = DeleteObject(blue_brush.into());
                let _ = EndPaint(hwnd, &ps);
            }
            LRESULT(0)
        }
        // SAFETY: Unhandled messages are forwarded to DefWindowProcW.
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

fn pump_messages() {
    let mut msg = MSG::default();
    // SAFETY: Standard Win32 non-blocking message pump for this thread.
    unsafe {
        while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    env_logger::init();

    // SAFETY: Sets per-monitor DPI awareness before any windows are created.
    let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };

    // SAFETY: `GetModuleHandleW(None)` returns the current executable's module handle.
    let hinstance = unsafe { GetModuleHandleW(None)? };

    let backdrop_wc = WNDCLASSW {
        lpfnWndProc: Some(backdrop_wnd_proc),
        hInstance: hinstance.into(),
        lpszClassName: BACKDROP_CLASS,
        ..Default::default()
    };
    let fg_wc = WNDCLASSW {
        lpfnWndProc: Some(foreground_wnd_proc),
        hInstance: hinstance.into(),
        lpszClassName: FOREGROUND_CLASS,
        ..Default::default()
    };

    // SAFETY: Registering distinct window classes with valid WndProc pointers.
    unsafe {
        RegisterClassW(&backdrop_wc);
        RegisterClassW(&fg_wc);
    }

    let ex_style = WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
    let style = WS_POPUP | WS_VISIBLE;

    // SAFETY: Creating owned popup windows with valid registered class names.
    let backdrop = OwnedWindow(unsafe {
        CreateWindowExW(
            ex_style,
            BACKDROP_CLASS,
            w!("vitrum-m1-backdrop"),
            style,
            200,
            200,
            400,
            300,
            None,
            None,
            Some(hinstance.into()),
            None,
        )?
    });

    // Centered directly over the red/green split of the backdrop window.
    // SAFETY: Creating owned popup window with valid registered class name.
    let foreground = OwnedWindow(unsafe {
        CreateWindowExW(
            ex_style,
            FOREGROUND_CLASS,
            w!("vitrum-m1-foreground"),
            style,
            250,
            250,
            300,
            200,
            None,
            None,
            Some(hinstance.into()),
            None,
        )?
    });

    // SAFETY: Both HWNDs are valid owned windows; ensure foreground sits above backdrop.
    unsafe {
        let _ = ShowWindow(backdrop.0, SW_SHOWNOACTIVATE);
        let _ = UpdateWindow(backdrop.0);
        let _ = ShowWindow(foreground.0, SW_SHOWNOACTIVATE);
        let _ = SetWindowPos(
            foreground.0,
            Some(HWND(std::ptr::null_mut::<c_void>())), // HWND_TOP
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
        let _ = UpdateWindow(foreground.0);
    }

    for _ in 0..10 {
        pump_messages();
        std::thread::sleep(Duration::from_millis(20));
    }

    let fg_hwnd = Hwnd::new(foreground.0.0 as isize).expect("valid foreground HWND");
    let config = CaptureConfig {
        excluded_windows: vec![fg_hwnd],
        borderless: true,
        exclude_cursor: true,
        allow_affinity_fallback: true,
    };

    let capture = MonitorCapture::start_for_window(Some(fg_hwnd), config)?;
    println!("Capture mode: {:?}", capture.mode());
    println!("Monitor rect: {:?}", capture.monitor_rect());
    if let Some(exclusions) = capture.session_exclusions() {
        println!("Session exclusions: {exclusions:?}");
        if !exclusions.contains(&fg_hwnd) {
            return Err("M1 FAIL: foreground HWND missing from session exclusion list".into());
        }
    }

    // Grab an initial frame, let DWM settle, then opportunistically grab a fresh frame.
    let first = capture.next_frame(Duration::from_secs(3))?;
    pump_messages();
    std::thread::sleep(Duration::from_millis(80));
    let frame = capture
        .next_frame(Duration::from_millis(250))
        .unwrap_or(first);

    let mut win_rc = RECT::default();
    // SAFETY: `foreground.0` is a live window.
    unsafe { GetWindowRect(foreground.0, &mut win_rc)? };
    let fg_rect = ScreenRect {
        left: win_rc.left,
        top: win_rc.top,
        right: win_rc.right,
        bottom: win_rc.bottom,
    };

    let (region, pixels) = capture.readback_screen_rect(&frame, fg_rect)?;
    let (left, right) = split_horizontal_bgra_stats(&pixels, region.width, region.height)
        .ok_or("failed to compute split stats")?;

    println!("Frame size: {}x{}", frame.width(), frame.height());
    println!("Readback region: {region:?}");
    println!(
        "Left half  RGB: ({:.1}, {:.1}, {:.1}) luma={:.3}",
        left.mean_r, left.mean_g, left.mean_b, left.mean_luma
    );
    println!(
        "Right half RGB: ({:.1}, {:.1}, {:.1}) luma={:.3}",
        right.mean_r, right.mean_g, right.mean_b, right.mean_luma
    );

    let left_is_red = left.mean_r > 180.0 && left.mean_g < 80.0 && left.mean_b < 80.0;
    let right_is_green = right.mean_g > 170.0 && right.mean_r < 80.0 && right.mean_b < 80.0;

    if !left_is_red || !right_is_green {
        return Err(format!(
            "M1 FAIL: expected RED left / GREEN right behind excluded BLUE window; got left=({:.1},{:.1},{:.1}) right=({:.1},{:.1},{:.1})",
            left.mean_r, left.mean_g, left.mean_b, right.mean_r, right.mean_g, right.mean_b
        )
        .into());
    }

    println!("M1 PASS: excluded blue window was omitted; captured red/green backdrop behind it.");
    Ok(())
}
