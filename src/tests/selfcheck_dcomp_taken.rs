//! A refused or dropped attach keeps no handle, also on the software adapter, which
//! destroys a released swap chain only after a flush.

use std::process::Command;
use std::time::Duration;

use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE, D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP, D3D_FEATURE_LEVEL,
    D3D_FEATURE_LEVEL_11_0, D3D11_PRIMITIVE_TOPOLOGY_LINELIST,
};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_RENDER_TARGET, D3D11_CPU_ACCESS_READ, D3D11_CREATE_DEVICE_BGRA_SUPPORT,
    D3D11_MAP_READ, D3D11_MAPPED_SUBRESOURCE, D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC,
    D3D11_USAGE_DEFAULT, D3D11_USAGE_STAGING, D3D11_VIEWPORT, D3D11CreateDevice,
};
use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessHandleCount};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW,
    WS_POPUP,
};
use windows_core::w;

use super::*;

/// Set in the child run, which has the process handle count to itself.
const CHILD: &str = "VITRUM_TAKEN_COUNT_CHILD";
const MEASURED: &str = "handles measured";
const SIZES: [(u32, u32); 4] = [(0, 0), (120, 80), (121, 79), (4096, 1)];

struct TestWindow(HWND);

impl TestWindow {
    fn new() -> Self {
        // SAFETY: A system window class needs no registration; valid parameters.
        let win = unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP,
                w!("STATIC"),
                w!("vitrum-taken-count"),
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

fn device(driver: D3D_DRIVER_TYPE) -> Option<ID3D11Device> {
    device_at(driver, D3D_FEATURE_LEVEL_11_0)
}

fn device_at(driver: D3D_DRIVER_TYPE, level: D3D_FEATURE_LEVEL) -> Option<ID3D11Device> {
    let mut device = None;
    // SAFETY: A live output slot; no adapter and no software module.
    unsafe {
        D3D11CreateDevice(
            None,
            driver,
            Default::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            Some(&[level]),
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            None,
        )
    }
    .ok()?;
    device
}

fn handle_count() -> i64 {
    let mut count = 0;
    // SAFETY: The pseudo handle of this process and a live `u32`.
    unsafe { GetProcessHandleCount(GetCurrentProcess(), &mut count) }.expect("handle count");
    i64::from(count)
}

/// Runs `round` once to load what is loaded once, then `rounds` times under `bound`.
fn grows_less(what: &str, rounds: u32, bound: i64, mut round: impl FnMut()) {
    round();
    let before = handle_count();
    for _ in 0..rounds {
        round();
    }
    let grown = handle_count() - before;
    println!("{what}: {grown} handles over {rounds} rounds");
    assert!(
        grown < bound,
        "{what}: {grown} handles over {rounds} rounds"
    );
}

/// A refused attach makes no swap chain, so nothing waits to be destroyed.
fn keeps_no_handle(what: &str, round: impl FnMut()) {
    grows_less(what, 100, 20, round);
}

/// The software adapter destroys a dropped swap chain late, the later the fewer cores
/// there are: up to 163 handles were seen waiting on one core and 13 on four, with no growth
/// over 3000 rounds. A drop that does not flush keeps a handle or two every round.
fn drops_keep_no_handle(what: &str, round: impl FnMut()) {
    grows_less(what, 500, 200, round);
}

fn measure(name: &str, device: &ID3D11Device) {
    let window = TestWindow::new();
    let other = TestWindow::new();
    let attach = |hwnd, (width, height)| DirectCompPresenter::new(device, hwnd, width, height);
    let refused = |hwnd, size| {
        let error = format!("{:?}", attach(hwnd, size).err().expect("refused"));
        assert!(error.contains("CreateTargetForHwnd"), "{name}: {error}");
    };
    let held = attach(window.hwnd(), (120, 80)).expect("first attach");
    let destroyed = TestWindow::new().hwnd();
    let missing = Hwnd::new(0x7FFF_FFF0).expect("non-null HWND");

    for (kind, hwnd) in [
        ("taken", window.hwnd()),
        ("missing", missing),
        ("destroyed", destroyed),
    ] {
        for size in SIZES {
            keeps_no_handle(&format!("{name} {kind} {size:?}"), || refused(hwnd, size));
        }
    }
    // The 500-round cases take the sizes and the ways of use in turn, to keep the run short.
    let mut sizes = SIZES.iter().cycle();
    drops_keep_no_handle(&format!("{name} drop"), || {
        let size = *sizes.next().expect("endless");
        drop(attach(other.hwnd(), size).expect("attach"));
    });
    drops_keep_no_handle(&format!("{name} present and drop"), || {
        let size = *sizes.next().expect("endless");
        let presenter = attach(other.hwnd(), size).expect("attach again");
        presenter.present().expect("present");
    });
    drops_keep_no_handle(&format!("{name} mixed"), || {
        refused(window.hwnd(), (120, 80));
        let mut presenter = attach(other.hwnd(), (64, 48)).expect("other window");
        presenter.resize(device, 80, 64).expect("resize");
        presenter.present().expect("present");
        refused(other.hwnd(), (120, 80));
    });

    // Every way a presenter can have been used before it is dropped.
    // SAFETY: A live device.
    let context = unsafe { device.GetImmediateContext() }.expect("context");
    let mut combos = Vec::new();
    for bound in [false, true] {
        for presented in [None, Some(false), Some(true)] {
            for resized in [false, true] {
                combos.push((bound, presented, resized));
            }
        }
    }
    assert_eq!(combos.len(), 12);
    let mut turn = combos.iter().cycle();
    drops_keep_no_handle(&format!("{name} used every way"), || {
        let (bound, presented, resized) = *turn.next().expect("endless");
        let mut presenter = attach(other.hwnd(), (120, 80)).expect("attach used");
        if resized {
            presenter.resize(device, 96, 64).expect("resize");
        }
        if bound {
            let rtv = presenter.backbuffer_rtv().expect("rtv").clone();
            // SAFETY: A live view of this device.
            unsafe { context.OMSetRenderTargets(Some(&[Some(rtv)]), None) };
        }
        if let Some(dirty) = presented {
            let rect = dirty.then_some(ScreenRect {
                left: 1,
                top: 1,
                right: 20,
                bottom: 20,
            });
            presenter.present().expect("first frame");
            presenter.present_dirty(rect).expect("second frame");
        }
    });

    // Many dropped together, and two devices taking turns.
    let windows: Vec<TestWindow> = (0..5).map(|_| TestWindow::new()).collect();
    drops_keep_no_handle(&format!("{name} five at once"), || {
        let all: Vec<_> = windows
            .iter()
            .map(|w| attach(w.hwnd(), (120, 80)).expect("one of five"))
            .collect();
        drop(all);
    });
    let second = device_at(D3D_DRIVER_TYPE_WARP, D3D_FEATURE_LEVEL_11_0).expect("second");
    drops_keep_no_handle(&format!("{name} two devices"), || {
        for device in [device, &second] {
            drop(DirectCompPresenter::new(device, other.hwnd(), 120, 80).expect("either"));
        }
    });

    // The refusals and drops left the held presenter working.
    for _ in 0..3 {
        drop(attach(other.hwnd(), (120, 80)).expect("neighbour"));
        assert!(held.wait_ready(1000), "{name}: the held one is ready");
        held.present().expect("the held one presents");
    }
    drop(held);
    drop(attach(window.hwnd(), (120, 80)).expect("a dropped window is free again"));
}

/// `Drop` flushes the immediate context, which is sound only on the thread that owns it.
#[test]
fn the_presenter_stays_on_its_thread() {
    trait OnlyIfSend<A> {
        fn check() {}
    }
    impl<T: ?Sized> OnlyIfSend<()> for T {}
    impl<T: ?Sized + Send> OnlyIfSend<u8> for T {}
    // Stops compiling, as ambiguous, if the presenter becomes `Send`.
    let _ = <DirectCompPresenter as OnlyIfSend<_>>::check;
}

/// An app that shares its immediate context finds it as it left it.
#[test]
fn dropping_a_presenter_leaves_the_context_alone() {
    let mut cases = 0;
    for driver in [D3D_DRIVER_TYPE_WARP, D3D_DRIVER_TYPE_HARDWARE] {
        let Some(device) = device(driver) else {
            assert_ne!(driver, D3D_DRIVER_TYPE_WARP, "WARP is always there");
            continue;
        };
        // SAFETY: A live device.
        let context = unsafe { device.GetImmediateContext() }.expect("context");
        let window = TestWindow::new();
        for (width, height) in SIZES {
            let texture = |usage, bind: i32, access: i32| {
                let desc = D3D11_TEXTURE2D_DESC {
                    Width: 1,
                    Height: 1,
                    MipLevels: 1,
                    ArraySize: 1,
                    Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    SampleDesc: DXGI_SAMPLE_DESC {
                        Count: 1,
                        Quality: 0,
                    },
                    Usage: usage,
                    BindFlags: bind as u32,
                    CPUAccessFlags: access as u32,
                    MiscFlags: 0,
                };
                let mut texture = None;
                // SAFETY: A valid description and a live output slot.
                unsafe { device.CreateTexture2D(&desc, None, Some(&mut texture)) }
                    .expect("texture");
                texture.expect("texture")
            };
            let own = texture(D3D11_USAGE_DEFAULT, D3D11_BIND_RENDER_TARGET.0, 0);
            let staging = texture(D3D11_USAGE_STAGING, 0, D3D11_CPU_ACCESS_READ.0);
            let mut view = None;
            // SAFETY: A render target texture of this device.
            unsafe { device.CreateRenderTargetView(&own, None, Some(&mut view)) }.expect("view");
            let viewport = D3D11_VIEWPORT {
                Width: 7.0,
                Height: 5.0,
                MaxDepth: 1.0,
                ..Default::default()
            };
            let presenter =
                DirectCompPresenter::new(&device, window.hwnd(), width, height).expect("attach");
            // SAFETY: Live objects of this device.
            unsafe {
                context.OMSetRenderTargets(Some(std::slice::from_ref(&view)), None);
                context.RSSetViewports(Some(&[viewport]));
                context.IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_LINELIST);
                context.ClearRenderTargetView(view.as_ref().expect("view"), &[0.0, 1.0, 0.0, 1.0]);
            }
            drop(presenter);

            let case = format!("{driver:?} {width}x{height}");
            let mut bound = [None];
            let mut viewports = [D3D11_VIEWPORT::default()];
            let mut count = 1;
            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            // SAFETY: Live output slots; the staging copy is mapped for reading and unmapped.
            unsafe {
                context.OMGetRenderTargets(Some(&mut bound), None);
                context.RSGetViewports(&mut count, Some(viewports.as_mut_ptr()));
                assert_eq!(bound[0], view, "{case}: render target");
                assert_eq!(viewports[0], viewport, "{case}: viewport");
                assert_eq!(
                    context.IAGetPrimitiveTopology(),
                    D3D11_PRIMITIVE_TOPOLOGY_LINELIST,
                    "{case}: topology"
                );
                context.CopyResource(&staging, &own);
                context
                    .Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))
                    .expect("map");
                let pixel = *mapped.pData.cast::<[u8; 4]>();
                context.Unmap(&staging, 0);
                assert_eq!(pixel, [0, 255, 0, 255], "{case}: the queued clear");
            }
            cases += 1;
        }
    }
    assert!(cases >= SIZES.len(), "{cases}");
}

#[test]
fn a_refused_or_dropped_attach_keeps_no_handle() {
    if std::env::var_os(CHILD).is_some() {
        std::thread::spawn(|| {
            std::thread::sleep(Duration::from_secs(120));
            std::process::exit(2);
        });
        let warp = device(D3D_DRIVER_TYPE_WARP).expect("WARP device");
        measure("warp", &warp);
        if let Some(hardware) = device(D3D_DRIVER_TYPE_HARDWARE) {
            measure("hardware", &hardware);
        }
        println!("{MEASURED}");
        return;
    }

    let (_, module) = module_path!().split_once("::").expect("module path");
    let name = format!("{module}::a_refused_or_dropped_attach_keeps_no_handle");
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
