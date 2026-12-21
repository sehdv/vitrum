//! Milestone 2 live verification:
//! Presents a live Dual-Kawase blurred copy of the red/green backdrop behind a
//! `WS_EX_NOREDIRECTIONBITMAP` window using DirectComposition's lower target (`topmost = false`).

use std::ffi::c_void;
use std::time::Duration;

use vitrum::{BlurBackdrop, CaptureConfig, Hwnd};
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

const BACKDROP_CLASS: PCWSTR = w!("VitrumM2Backdrop");
const GLASS_CLASS: PCWSTR = w!("VitrumM2Glass");

const RED_COLOR: COLORREF = COLORREF(0x00_1E_1E_EB);
const GREEN_COLOR: COLORREF = COLORREF(0x00_28_DC_1E);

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
                let _ = GetClientRect(hwnd, &mut rc);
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
                let red = CreateSolidBrush(RED_COLOR);
                let green = CreateSolidBrush(GREEN_COLOR);
                let _ = FillRect(hdc, &left, red);
                let _ = FillRect(hdc, &right, green);
                let _ = DeleteObject(red.into());
                let _ = DeleteObject(green.into());
                let _ = EndPaint(hwnd, &ps);
            }
            LRESULT(0)
        }
        // SAFETY: Unhandled messages are forwarded to DefWindowProcW.
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

unsafe extern "system" fn glass_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: `WS_EX_NOREDIRECTIONBITMAP` windows render via DirectComposition, not GDI.
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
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
    // SAFETY: Per-monitor DPI awareness before creating windows.
    let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    // SAFETY: Current process module handle.
    let hinstance = unsafe { GetModuleHandleW(None)? };

    // SAFETY: Registering distinct window classes with valid WndProc pointers.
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

    // SAFETY: Creating owned popup windows.
    let backdrop = OwnedWindow(unsafe {
        CreateWindowExW(
            backdrop_ex,
            BACKDROP_CLASS,
            w!("vitrum-m2-backdrop"),
            style,
            180,
            180,
            440,
            320,
            None,
            None,
            Some(hinstance.into()),
            None,
        )?
    });
    // SAFETY: Creating owned DirectComposition host window above the backdrop.
    let glass_win = OwnedWindow(unsafe {
        CreateWindowExW(
            glass_ex,
            GLASS_CLASS,
            w!("vitrum-m2-glass"),
            style,
            230,
            230,
            340,
            220,
            None,
            None,
            Some(hinstance.into()),
            None,
        )?
    });

    // SAFETY: Both windows are valid; place glass window above backdrop without stealing focus.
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
    let mut blur_backdrop = BlurBackdrop::attach(hwnd, CaptureConfig::default())?;
    println!("M2 attached in capture mode: {:?}", blur_backdrop.mode());

    blur_backdrop.render_once(Duration::from_secs(3), 4, 1.2)?;
    pump_messages();
    println!(
        "M2 PASS: captured, Dual-Kawase blurred (4 passes), and presented via DirectComposition."
    );
    Ok(())
}
