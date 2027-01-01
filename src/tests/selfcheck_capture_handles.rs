//! A taken window is refused before a capture item is made, which Windows never frees (child
//! module of `renderer`).

use std::process::Command;

use windows::Graphics::Capture::GraphicsCaptureSession;
use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessHandleCount};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW,
    WS_POPUP,
};
use windows_core::w;

use super::*;

/// Set in the child run, which has the process handle count to itself.
const CHILD: &str = "VITRUM_CAPTURE_COUNT_CHILD";
const MEASURED: &str = "handles measured";

struct TestWindow(HWND);

impl TestWindow {
    fn new() -> Self {
        // SAFETY: A system window class needs no registration; valid parameters.
        let win = unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP,
                w!("STATIC"),
                w!("vitrum-capture-count"),
                WS_POPUP,
                600,
                400,
                120,
                80,
                None,
                None,
                None,
                None,
            )
        };
        Self(win.expect("create test HWND"))
    }

    fn hwnd(&self) -> Hwnd {
        Hwnd::new(self.0.0 as isize).expect("non-null HWND")
    }
}

impl Drop for TestWindow {
    fn drop(&mut self) {
        // SAFETY: Owned test window.
        let _ = unsafe { DestroyWindow(self.0) };
    }
}

fn attach(hwnd: Hwnd, config: CaptureConfig) -> Result<GlassRenderer, CaptureError> {
    GlassRenderer::attach(hwnd, config, GlassOptions::default())
}

fn handle_count() -> i64 {
    let mut count = 0;
    // SAFETY: The pseudo handle of this process and a live `u32`.
    unsafe { GetProcessHandleCount(GetCurrentProcess(), &mut count) }.expect("handle count");
    i64::from(count)
}

#[test]
fn a_failed_attach_over_the_screen_keeps_no_handle() {
    if std::env::var_os(CHILD).is_none() {
        let (_, module) = module_path!().split_once("::").expect("module path");
        let name = format!("{module}::a_failed_attach_over_the_screen_keeps_no_handle");
        let run = Command::new(std::env::current_exe().expect("test binary"))
            .args([&name, "--exact", "--nocapture"])
            .env(CHILD, "1")
            .output()
            .expect("start the child run");
        let out = String::from_utf8_lossy(&run.stdout);
        let err = String::from_utf8_lossy(&run.stderr);
        println!("{out}");
        assert!(
            run.status.success() && out.contains(MEASURED),
            "child run {}:\n{out}\n{err}",
            run.status
        );
        return;
    }
    let window = TestWindow::new();
    // Holds the window without a capture: a running one hides what a new item leaves behind.
    let held = crate::d3d::D3dContext::new().expect("D3D device");
    let _held =
        DirectCompPresenter::new(&held.device, window.hwnd(), 120, 80).expect("free window");
    if !GraphicsCaptureSession::IsSupported().unwrap_or(false) {
        println!("no capture on this machine; {MEASURED}");
        return;
    }
    let refused = || {
        assert!(attach(window.hwnd(), CaptureConfig::default()).is_err());
    };
    refused();
    let before = handle_count();
    for _ in 0..100 {
        refused();
    }
    let grown = handle_count() - before;
    println!("{grown} handles over 100 refused attaches; {MEASURED}");
    assert!(grown < 20, "{grown} handles over 100 refused attaches");
}
