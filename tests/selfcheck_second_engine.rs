//! A second capture or engine in one process, after the first one's thread ended.
//!
//! The fault killed the whole process, so every test runs its scenario in a child process
//! (this test program again) and checks how that ends.

use std::process::Command;
use std::sync::{Arc, Barrier};
use std::thread;
use std::time::{Duration, Instant};

use vitrum::{
    CaptureConfig, CaptureError, GlassEngine, GlassOptions, Hwnd, MonitorCapture, PowerPolicy,
    WindowStatus,
};
use windows::Graphics::Capture::GraphicsCaptureSession;
use windows::Win32::Foundation::{
    CO_E_NOTINITIALIZED, CO_E_SERVER_EXEC_FAILURE, HWND, LPARAM, LRESULT, WPARAM,
};
use windows::Win32::System::Com::{
    APTTYPE, APTTYPE_MAINSTA, APTTYPE_MTA, APTTYPE_STA, APTTYPEQUALIFIER,
    APTTYPEQUALIFIER_IMPLICIT_MTA, APTTYPEQUALIFIER_NONE, COINIT_APARTMENTTHREADED,
    COINIT_MULTITHREADED, CoGetApartmentType, CoInitializeEx, CoUninitialize,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, MSG, PM_REMOVE, PeekMessageW,
    RegisterClassW, WNDCLASSW, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_POPUP, WS_VISIBLE,
};
use windows_core::w;

const CHILD: &str = "VITRUM_SECOND_ENGINE_CHILD";
const CHILD_DEADLINE: Duration = Duration::from_secs(180);
/// Time for Windows to unload what it unloads after the last thread of an apartment ended.
const SETTLE: Duration = Duration::from_millis(500);

/// Runs `scenario` in a child process that runs only the test `name`.
fn in_child(name: &str, scenario: fn()) {
    if std::env::var_os(CHILD).is_some() {
        let _ = env_logger::try_init();
        scenario();
        return;
    }
    let exe = std::env::current_exe().expect("test executable");
    let mut child = Command::new(exe)
        .args([name, "--exact", "--nocapture"])
        .env(CHILD, "1")
        .spawn()
        .expect("spawn child test process");
    let deadline = Instant::now() + CHILD_DEADLINE;
    loop {
        if let Some(status) = child.try_wait().expect("poll child") {
            assert!(status.success(), "child of {name} ended with {status}");
            return;
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!("child of {name} still ran after {CHILD_DEADLINE:?}");
        }
        thread::sleep(Duration::from_millis(50));
    }
}

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // SAFETY: Forwards every message unchanged.
    unsafe { DefWindowProcW(hwnd, msg, w, l) }
}

struct TestWindow(HWND);

impl TestWindow {
    fn new() -> Self {
        // SAFETY: Current executable module handle.
        let instance = unsafe { GetModuleHandleW(None) }.expect("module handle");
        let class = w!("VitrumSecondEngine");
        // SAFETY: Registering again fails harmlessly; the class then already exists.
        unsafe {
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(wnd_proc),
                hInstance: instance.into(),
                lpszClassName: class,
                ..Default::default()
            });
        }
        // SAFETY: A small popup of the class registered above.
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP,
                class,
                w!("vitrum-second-engine"),
                WS_POPUP | WS_VISIBLE,
                100,
                100,
                120,
                80,
                None,
                None,
                Some(instance.into()),
                None,
            )
        }
        .expect("create test window");
        Self(hwnd)
    }

    fn id(&self) -> Hwnd {
        Hwnd::new(self.0.0 as isize).expect("non-null window")
    }
}

impl Drop for TestWindow {
    fn drop(&mut self) {
        // SAFETY: Owned window, destroyed on the thread that created it.
        let _ = unsafe { DestroyWindow(self.0) };
    }
}

/// Handles this thread's window messages for `time`.
fn pump(time: Duration) {
    let end = Instant::now() + time;
    while Instant::now() < end {
        let mut msg = MSG::default();
        // SAFETY: `msg` is a valid out-parameter for this thread's queue.
        while unsafe { PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE) }.as_bool() {
            // SAFETY: `msg` was just filled by `PeekMessageW`.
            unsafe { DispatchMessageW(&msg) };
        }
        thread::sleep(Duration::from_millis(10));
    }
}

/// Starts `count` engines at once, waits until each reports a state, then drops them all.
/// `GlassEngine::drop` joins the engine thread, so the thread has ended when this returns.
/// Returns whether every one of them captured.
fn engine_round(round: &str, count: usize) -> bool {
    let engines: Vec<(TestWindow, GlassEngine)> = (0..count)
        .map(|_| {
            let window = TestWindow::new();
            let engine = GlassEngine::start(PowerPolicy::default());
            engine.attach(window.id(), GlassOptions::default());
            (window, engine)
        })
        .collect();

    let mut captured = true;
    for (window, engine) in &engines {
        let settled = Instant::now() + Duration::from_secs(5);
        let deadline = Instant::now() + Duration::from_secs(60);
        let status: WindowStatus = loop {
            match engine.status(window.id()) {
                Some(status @ (WindowStatus::Running | WindowStatus::Fallback)) => break status,
                Some(status) if Instant::now() >= settled => break status,
                _ => assert!(
                    Instant::now() < deadline,
                    "{round}: engine reports no state"
                ),
            }
            pump(Duration::from_millis(20));
        };
        println!("{round}: {status:?}");
        captured &= status == WindowStatus::Running;
    }
    pump(Duration::from_millis(100));
    for (window, engine) in engines {
        drop(engine);
        drop(window);
    }
    pump(SETTLE);
    captured
}

#[test]
fn an_engine_can_follow_a_dropped_one() {
    in_child("an_engine_can_follow_a_dropped_one", || {
        let first = engine_round("first", 1);
        let later = [
            engine_round("second", 1),
            engine_round("third", 1),
            thread::spawn(|| engine_round("other thread", 1))
                .join()
                .expect("round on another thread"),
            engine_round("two at once", 2),
            engine_round("after two", 1),
        ];
        assert!(
            !first || later.iter().all(|&captured| captured),
            "the first engine captured, later ones: {later:?}"
        );
    });
}

/// What the calling application did to its thread before the capture.
#[derive(Clone, Copy, Debug)]
enum Apartment {
    Untouched,
    SingleThreaded,
    MultiThreaded,
}

use Apartment::{MultiThreaded as Own, SingleThreaded as Sta, Untouched as Mta};

/// The calling thread's apartment; `None` when it has none.
fn apartment_type() -> Option<(APTTYPE, APTTYPEQUALIFIER)> {
    let mut kind = APTTYPE::default();
    let mut qualifier = APTTYPEQUALIFIER::default();
    // SAFETY: Both arguments are valid out-parameters.
    match unsafe { CoGetApartmentType(&mut kind, &mut qualifier) } {
        Ok(()) => Some((kind, qualifier)),
        Err(err) if err.code() == CO_E_NOTINITIALIZED => None,
        Err(err) => panic!("CoGetApartmentType: {err}"),
    }
}

/// Starts a capture, trying again while Windows could not start its server in time.
fn start_capture(apartment: Apartment) -> Result<MonitorCapture, CaptureError> {
    for retry in 1..=5 {
        match MonitorCapture::start_for_window(None, CaptureConfig::default()) {
            Err(CaptureError::Windows { context, source })
                if source.code() == CO_E_SERVER_EXEC_FAILURE =>
            {
                println!("{apartment:?}: retry {retry} of 5: {context}: {source}");
                thread::sleep(Duration::from_secs(1));
            }
            result => return result,
        }
    }
    MonitorCapture::start_for_window(None, CaptureConfig::default())
}

/// Captures on the calling thread, drops the capture and reports whether it started.
fn capture_once(apartment: Apartment) -> bool {
    let own = match apartment {
        Mta => None,
        Sta => Some(COINIT_APARTMENTTHREADED),
        Own => Some(COINIT_MULTITHREADED),
    };
    if let Some(model) = own {
        // SAFETY: Balanced by `CoUninitialize` below, on the same thread.
        unsafe { CoInitializeEx(None, model) }
            .ok()
            .expect("enter the apartment");
    }
    let captured = match start_capture(apartment) {
        Ok(capture) => {
            let frame = capture.next_frame(Duration::from_millis(500));
            println!("{apartment:?}: captured, frame: {}", frame.is_ok());
            true
        }
        Err(err) => {
            // The system, asked directly, is the judge of whether capture is supported.
            let refused =
                matches!(&err, CaptureError::Unsupported(why) if !why.contains("monitor"));
            assert!(
                !(refused && GraphicsCaptureSession::IsSupported().unwrap_or(false)),
                "{apartment:?}: refused although the system supports capture: {err}"
            );
            let err = err.to_string();
            println!("{apartment:?}: no capture: {err}");
            assert!(
                !err.contains("RoInitialize") && !err.contains("CoIncrementMTAUsage"),
                "{apartment:?}: the apartment step refused the capture: {err}"
            );
            false
        }
    };
    let (kind, qualifier) = apartment_type().expect("an apartment after a capture");
    if matches!(apartment, Sta) {
        assert!(
            kind == APTTYPE_STA || kind == APTTYPE_MAINSTA,
            "capture changed the thread's apartment to {kind:?}"
        );
    } else {
        assert_eq!(
            (kind, qualifier),
            (APTTYPE_MTA, APTTYPEQUALIFIER_NONE),
            "{apartment:?}: apartment after capture"
        );
    }
    if own.is_some() {
        // SAFETY: Balances the successful `CoInitializeEx` above.
        unsafe { CoUninitialize() };
    }
    captured
}

/// Each step is a set of threads that capture at once; all of them end before the next step.
/// The first step is the first capture of this process.
fn capture_on_ending_threads(steps: &[Vec<Apartment>]) {
    let on_new_thread = || thread::spawn(apartment_type).join().expect("probe thread");
    assert_eq!(on_new_thread(), None, "an apartment before any capture");

    let mut results = Vec::new();
    for (index, step) in steps.iter().enumerate() {
        let start = Arc::new(Barrier::new(step.len()));
        let threads: Vec<_> = step
            .iter()
            .map(|&apartment| {
                let start = Arc::clone(&start);
                thread::spawn(move || {
                    start.wait();
                    capture_once(apartment)
                })
            })
            .collect();
        for handle in threads {
            results.push(handle.join().expect("capture thread"));
        }
        // All capture threads have ended; holds also where nothing can be captured.
        assert_eq!(
            on_new_thread(),
            Some((APTTYPE_MTA, APTTYPEQUALIFIER_IMPLICIT_MTA)),
            "after step {index} {step:?}: the apartment was not kept"
        );
        // Every second step starts right after the threads ended.
        if index % 2 == 0 {
            thread::sleep(SETTLE);
        }
    }

    assert_eq!(results.len(), steps.iter().map(Vec::len).sum::<usize>());
    assert!(
        results.iter().all(|&captured| captured == results[0]),
        "only some captures started: {results:?}"
    );
}

/// Steps of one to four threads in changing apartments.
fn mixed_steps() -> impl Iterator<Item = Vec<Apartment>> {
    (0..12).map(|n| {
        (0..1 + n % 4)
            .map(|i| [Mta, Sta, Own][(n + i * (1 + n / 4)) % 3])
            .collect()
    })
}

#[test]
fn capture_follows_an_ended_thread() {
    in_child("capture_follows_an_ended_thread", || {
        let mut steps = vec![vec![Mta], vec![Mta], vec![Sta], vec![Own]];
        steps.extend(mixed_steps());
        capture_on_ending_threads(&steps);
    });
}

#[test]
fn capture_first_used_from_a_single_threaded_apartment() {
    in_child(
        "capture_first_used_from_a_single_threaded_apartment",
        || {
            capture_on_ending_threads(&[
                vec![Sta],
                vec![Mta],
                vec![Sta],
                vec![Sta, Sta],
                vec![Own],
            ]);
        },
    );
}

#[test]
fn capture_first_used_from_an_application_owned_apartment() {
    in_child(
        "capture_first_used_from_an_application_owned_apartment",
        || {
            capture_on_ending_threads(&[vec![Own], vec![Own], vec![Mta], vec![Sta]]);
        },
    );
}

#[test]
fn capture_first_used_by_many_threads_at_once() {
    in_child("capture_first_used_by_many_threads_at_once", || {
        let many = [Mta, Sta, Own].repeat(4);
        capture_on_ending_threads(&[many.clone(), vec![Mta], many]);
    });
}
