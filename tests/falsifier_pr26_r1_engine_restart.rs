#![allow(warnings, clippy::all)]
//! Engines started, stopped and started again through the public API, and windows hidden and
//! shown around their first frame. A fault here ends the process, so each test runs its scenario
//! in a child process and checks how that ends.

use std::process::Command;
use std::sync::{Arc, Barrier, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use vitrum::{GlassEngine, GlassOptions, Hwnd, PowerPolicy, WindowStatus, WindowVisibility};
use windows::Graphics::Capture::GraphicsCaptureSession;
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{
    COINIT_APARTMENTTHREADED, COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, DispatchMessageW, MSG, PM_REMOVE, PeekMessageW, SW_HIDE,
    SW_SHOWNOACTIVATE, ShowWindow, WINDOW_STYLE, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP, WS_VISIBLE,
};
use windows_core::w;

const CHILD: &str = "VITRUM_FALSIFIER_PR26_CHILD";
const CHILD_LIMIT: Duration = Duration::from_secs(400);
const LIMIT: Duration = Duration::from_secs(60);

fn in_child(name: &str, scenario: fn()) {
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
    if std::env::var_os(CHILD).is_some() {
        scenario();
        println!("scenario finished");
    } else {
        let _turn = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
        let mut child = Command::new(std::env::current_exe().expect("test executable"))
            .args([name, "--exact", "--nocapture"])
            .env(CHILD, "1")
            .spawn()
            .expect("spawn the child");
        let start = Instant::now();
        let status = loop {
            if let Some(status) = child.try_wait().expect("poll the child") {
                break status;
            }
            if start.elapsed() > CHILD_LIMIT {
                let _ = child.kill();
                let _ = child.wait();
                panic!("the child of {name} still ran after {CHILD_LIMIT:?}");
            }
            thread::sleep(Duration::from_millis(50));
        };
        assert!(status.success(), "the child of {name} ended with {status}");
    }
}

struct Window(HWND);

impl Window {
    fn open(slot: i32, visible: bool) -> Self {
        let shown = if visible { WS_VISIBLE } else { WINDOW_STYLE(0) };
        let window = unsafe {
            CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP,
                w!("STATIC"),
                w!("vitrum-falsifier-pr26"),
                WS_POPUP | shown,
                40 + 130 * slot,
                200,
                110,
                70,
                None,
                None,
                None,
                None,
            )
        };
        Self(window.expect("create the test window"))
    }

    fn id(&self) -> Hwnd {
        Hwnd::new(self.0.0 as isize).expect("non-null window")
    }

    fn show(&self, visible: bool) {
        let how = if visible { SW_SHOWNOACTIVATE } else { SW_HIDE };
        let _ = unsafe { ShowWindow(self.0, how) };
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        let _ = unsafe { DestroyWindow(self.0) };
    }
}

fn pump(time: Duration) {
    let end = Instant::now() + time;
    loop {
        let mut msg = MSG::default();
        while unsafe { PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE) }.as_bool() {
            unsafe { DispatchMessageW(&msg) };
        }
        if Instant::now() >= end {
            break;
        }
        thread::sleep(Duration::from_millis(2));
    }
}

fn wait_for(what: &str, mut done: impl FnMut() -> bool) {
    let start = Instant::now();
    while !done() {
        assert!(start.elapsed() < LIMIT, "{what}: not within {LIMIT:?}");
        pump(Duration::from_millis(5));
    }
}

/// Waits until `engine` has drawn `window`. Windows sometimes cannot start its capture server in
/// time on a busy machine; the engine then says Fallback, and the window is attached again.
fn wait_drawn(case: &str, engine: &GlassEngine, window: &Window) {
    let mut again = 0;
    wait_for(&format!("{case}: a drawn frame"), || {
        let status = engine.status(window.id());
        if status == Some(WindowStatus::Fallback) {
            again += 1;
            assert!(again <= 5, "{case}: the engine cannot capture");
            engine.detach(window.id());
            pump(Duration::from_secs(1));
            engine.attach(window.id(), GlassOptions::default());
            pump(Duration::from_millis(200));
        }
        status == Some(WindowStatus::Running) && engine.metrics().frames_rendered > 0
    });
}

fn start(window: &Window) -> GlassEngine {
    let engine = GlassEngine::start(PowerPolicy::default());
    engine.attach(window.id(), GlassOptions::default());
    engine
}

/// Asked last, so that this test does not itself set up the capture classes first.
fn assert_capture_supported() {
    assert!(
        GraphicsCaptureSession::IsSupported().expect("ask Windows"),
        "this test needs a Windows that can capture"
    );
}

#[derive(Clone, Copy, Debug)]
enum Apartment {
    Untouched,
    Single,
    Multi,
}

/// Every apartment of the calling thread x engines at once x who drops them x with and without a
/// pause. All threads of a round end before the next one starts.
#[test]
fn keeps_engines_restarting_from_any_thread() {
    in_child("keeps_engines_restarting_from_any_thread", || {
        let mut rounds = 0;
        for count in 1..=3usize {
            for apartment in [Apartment::Untouched, Apartment::Single, Apartment::Multi] {
                for dropped_elsewhere in [false, true] {
                    let case =
                        format!("{count} x {apartment:?}, dropped elsewhere {dropped_elsewhere}");
                    let together = Arc::new(Barrier::new(count));
                    let threads: Vec<_> = (0..count)
                        .map(|slot| {
                            let together = Arc::clone(&together);
                            let case = case.clone();
                            thread::spawn(move || {
                                let model = match apartment {
                                    Apartment::Untouched => None,
                                    Apartment::Single => Some(COINIT_APARTMENTTHREADED),
                                    Apartment::Multi => Some(COINIT_MULTITHREADED),
                                };
                                if let Some(model) = model {
                                    unsafe { CoInitializeEx(None, model) }
                                        .ok()
                                        .expect("enter the apartment");
                                }
                                let window = Window::open(slot as i32, true);
                                together.wait();
                                let engine = start(&window);
                                wait_drawn(&case, &engine, &window);
                                if dropped_elsewhere {
                                    let dropper = thread::spawn(move || drop(engine));
                                    wait_for(&case, || dropper.is_finished());
                                    dropper.join().expect("drop on another thread");
                                } else {
                                    drop(engine);
                                }
                                drop(window);
                                if model.is_some() {
                                    unsafe { CoUninitialize() };
                                }
                            })
                        })
                        .collect();
                    for handle in threads {
                        handle.join().expect(&case);
                    }
                    rounds += 1;
                    if rounds % 2 == 1 {
                        thread::sleep(Duration::from_millis(400));
                    }
                }
            }
        }
        assert_eq!(rounds, 18);
        assert_capture_supported();
    });
}

/// Engines dropped at every stage of their first frame, also while the next one already starts.
#[test]
fn keeps_the_next_engine_working_after_an_early_drop() {
    in_child("keeps_the_next_engine_working_after_an_early_drop", || {
        let mut cases = 0;
        for wait_ms in [0u64, 1, 5, 20, 60, 150] {
            for overlap in [false, true] {
                let case = format!("dropped after {wait_ms} ms, overlap {overlap}");
                let (first, second) = (Window::open(0, true), Window::open(1, true));
                let early = start(&first);
                pump(Duration::from_millis(wait_ms));
                let next = if overlap {
                    let next = start(&second);
                    drop(early);
                    next
                } else {
                    drop(early);
                    start(&second)
                };
                wait_drawn(&case, &next, &second);
                // The window of the dropped engine can be taken over.
                next.attach(first.id(), GlassOptions::default());
                wait_for(&case, || {
                    next.status(first.id()) == Some(WindowStatus::Running)
                });
                cases += 1;
            }
        }
        assert_eq!(cases, 12);
        assert_capture_supported();
    });
}

/// A window hidden and shown at every stage of its first frame is drawn, and once it runs it is
/// not called paused while it stays visible.
#[test]
fn keeps_drawing_a_window_hidden_around_its_first_frame() {
    in_child(
        "keeps_drawing_a_window_hidden_around_its_first_frame",
        || {
            let mut cases = 0;
            for visible_first in [true, false] {
                for wait_ms in [0u64, 5, 20, 50, 200] {
                    let case = format!("visible first {visible_first}, hidden after {wait_ms} ms");
                    let window = Window::open(0, visible_first);
                    let engine = start(&window);
                    for _ in 0..2 {
                        pump(Duration::from_millis(wait_ms));
                        window.show(false);
                        wait_for(&case, || {
                            matches!(engine.status(window.id()), Some(WindowStatus::Paused(_)))
                        });
                        window.show(true);
                    }
                    wait_drawn(&case, &engine, &window);
                    let running = Instant::now();
                    while running.elapsed() < Duration::from_millis(300) {
                        let status = engine.status(window.id());
                        // A window of another program may cover ours on a shared desktop.
                        assert!(
                            matches!(
                                status,
                                Some(
                                    WindowStatus::Running
                                        | WindowStatus::Paused(WindowVisibility::Occluded)
                                )
                            ),
                            "{case}: {status:?}"
                        );
                        pump(Duration::from_millis(5));
                    }
                    cases += 1;
                }
            }
            assert_eq!(cases, 10);
            assert_capture_supported();
        },
    );
}
