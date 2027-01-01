//! A failed attach leaves no handle behind.

use std::process::Command;
use std::time::Duration;

use windows::Win32::Graphics::Dxgi::IDXGISwapChain2;
use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessHandleCount};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, GetDesktopWindow, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP,
    WS_EX_TOOLWINDOW, WS_POPUP,
};
use windows_core::w;

use super::*;
use crate::d3d::D3dContext;

/// Set in the child run, which has the process handle count to itself.
const CHILD: &str = "VITRUM_HANDLE_COUNT_CHILD";
const MEASURED: &str = "handles measured";
const BOUND: i64 = 20;

/// A hidden 120 x 80 window of our own.
struct TestWindow(HWND);

impl TestWindow {
    fn new() -> Self {
        // SAFETY: A system window class needs no registration; valid parameters.
        let win = unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP,
                w!("STATIC"),
                w!("vitrum-handle-count"),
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

fn handle_count() -> i64 {
    let mut count = 0;
    // SAFETY: The pseudo handle of this process and a live `u32`.
    unsafe { GetProcessHandleCount(GetCurrentProcess(), &mut count) }.expect("handle count");
    i64::from(count)
}

fn attach(d3d: &D3dContext, hwnd: Hwnd) -> Result<DirectCompPresenter, CaptureError> {
    DirectCompPresenter::new(&d3d.device, hwnd, 120, 80)
}

/// An attach that has to fail at `step`.
fn fail(d3d: &D3dContext, hwnd: Hwnd, step: &str) {
    let error = attach(d3d, hwnd).err().expect("attach must fail");
    let error = format!("{error:?}");
    assert!(error.contains(step), "failed elsewhere: {error}");
}

/// Runs `round` once to load what is loaded once, then `rounds` times under the bound.
fn keeps_no_handle(what: &str, rounds: u32, mut round: impl FnMut()) {
    round();
    let before = handle_count();
    for _ in 0..rounds {
        round();
    }
    let grown = handle_count() - before;
    println!("{what}: {grown} handles over {rounds} rounds");
    assert!(
        grown < BOUND,
        "{what}: {grown} handles over {rounds} rounds"
    );
}

fn measure() {
    const TAKEN: &str = "CreateTargetForHwnd(topmost=false)";
    let d3d = D3dContext::new().expect("hardware or WARP D3D11 device");
    let window = TestWindow::new();
    let other = TestWindow::new();

    let held = attach(&d3d, window.hwnd()).expect("first attach");
    assert_eq!(held.waitable_handle.is_some(), held.swap_chain_flags != 0);
    assert!(held.wait_ready(1000), "a fresh presenter is ready");
    held.present().expect("present");
    keeps_no_handle("taken window", 100, || fail(&d3d, window.hwnd(), TAKEN));

    // A window that does not exist.
    let gone = Hwnd::new(0x7FFF_FFF0).expect("non-null HWND");
    keeps_no_handle("no window", 100, || fail(&d3d, gone, TAKEN));

    // Failures between successes on another window.
    keeps_no_handle("mixed", 50, || {
        fail(&d3d, window.hwnd(), TAKEN);
        drop(attach(&d3d, other.hwnd()).expect("other window"));
    });
    drop(held);

    keeps_no_handle("make and drop", 50, || {
        drop(attach(&d3d, window.hwnd()).expect("attach again"));
    });
    every_refusal_keeps_no_handle(&d3d);
}

/// Every way the window lookup refuses an attach, at every kind of size.
fn every_refusal_keeps_no_handle(d3d: &D3dContext) {
    const SIZES: [(u32, u32); 6] = [
        (0, 0),
        (1, 1),
        (120, 80),
        (121, 79),
        (4096, 1),
        (1, u32::MAX),
    ];
    let second = D3dContext::new().expect("second device");
    let window = TestWindow::new();
    let held = attach(d3d, window.hwnd()).expect("first attach");
    let destroyed = TestWindow::new().hwnd();
    // SAFETY: Reads the handle of the desktop window, which another process owns.
    let desktop = unsafe { GetDesktopWindow() };
    let refusals = [
        ("taken", d3d, window.hwnd()),
        ("taken, other device", &second, window.hwnd()),
        ("destroyed", d3d, destroyed),
        ("never made", d3d, Hwnd::new(-2).expect("non-null HWND")),
        (
            "desktop",
            d3d,
            Hwnd::new(desktop.0 as isize).expect("desktop HWND"),
        ),
    ];
    let mut cases = 0;
    keeps_no_handle("every refusal", 10, || {
        for (kind, device, hwnd) in refusals {
            for (width, height) in SIZES {
                let result = DirectCompPresenter::new(&device.device, hwnd, width, height);
                let error = format!("{:?}", result.err());
                assert!(
                    error.contains("CreateTargetForHwnd"),
                    "{kind} {width}x{height}: {error}"
                );
                cases += 1;
            }
        }
    });
    assert_eq!(cases, 11 * 5 * 6);
    drop(held);
}

#[test]
fn a_successful_attach_is_as_before() {
    let d3d = D3dContext::new().expect("hardware or WARP D3D11 device");
    let window = TestWindow::new();
    let mut cases = 0;
    for (width, height) in [(0, 0), (1, 1), (120, 80), (121, 79), (4096, 1)] {
        let case = format!("{width}x{height}");
        let mut presenter =
            DirectCompPresenter::new(&d3d.device, window.hwnd(), width, height).expect("attach");
        assert_eq!(
            presenter.size(),
            clamp_surface_size(width, height),
            "{case}"
        );
        let waitable = presenter.swap_chain_flags != 0;
        assert_eq!(presenter.waitable_handle.is_some(), waitable, "{case}");
        if waitable {
            let chain: IDXGISwapChain2 = presenter.swap_chain.cast().expect("swap chain 2");
            // SAFETY: A live waitable swap chain.
            let latency = unsafe { chain.GetMaximumFrameLatency() }.expect("latency");
            assert_eq!(latency, 1, "{case}");
            assert!(presenter.wait_ready(1000), "{case}: a fresh one is ready");
            assert!(!presenter.wait_ready(0), "{case}: for one frame only");
            presenter.present().expect("present");
            assert!(presenter.wait_ready(1000), "{case}: ready after a frame");
        }
        presenter.resize(&d3d.device, 64, 48).expect("resize");
        presenter.present().expect("present after resize");
        cases += 1;
    }
    assert_eq!(cases, 5);
}

/// No test can make a step after `CreateTargetForHwnd` fail, so this reads the source.
/// shortcut: asks for "taken last", replace it if the handle gets an owner that closes it.
#[test]
fn nothing_can_fail_once_the_handle_is_taken() {
    let source = include_str!("../dcomp.rs");
    let (_, after) = source
        .split_once("sc2.GetFrameLatencyWaitableObject()")
        .expect("the handle is taken");
    let (rest, _) = after.split_once("Ok(Self {").expect("the constructor ends");
    assert!(
        !rest.contains('?') && !rest.contains("return"),
        "the constructor can leave with the handle:\n{rest}"
    );
}

#[test]
fn an_attach_keeps_no_handle() {
    if std::env::var_os(CHILD).is_some() {
        std::thread::spawn(|| {
            std::thread::sleep(Duration::from_secs(120));
            std::process::exit(2);
        });
        measure();
        println!("{MEASURED}");
        return;
    }

    let (_, module) = module_path!().split_once("::").expect("module path");
    let name = format!("{module}::an_attach_keeps_no_handle");
    let run = Command::new(std::env::current_exe().expect("test binary"))
        .args([&name, "--exact", "--test-threads=1", "--nocapture"])
        .env(CHILD, "1")
        .output()
        .expect("start the child run");
    let out = String::from_utf8_lossy(&run.stdout);
    let err = String::from_utf8_lossy(&run.stderr);
    assert!(
        run.status.success() && out.contains(MEASURED),
        "child run {}:\n{out}\n{err}",
        run.status
    );
}
