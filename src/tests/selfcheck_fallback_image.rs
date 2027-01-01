//! Attack on the fallback picture: every kind of capture error, random command
//! sequences against a model of the spec, and a rebuild by the real worker.

use super::tests::{LiquidWindow, settings};
use super::*;
use crate::backdrop::{BackdropArea, BackdropImage};
use crate::types::ScreenRect;

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{
    HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetWindowPos,
};
use windows::core::HRESULT;

type Failure = fn() -> CaptureError;

fn windows_error(code: u32) -> CaptureError {
    CaptureError::win(
        "test",
        windows::core::Error::from_hresult(HRESULT(code as i32)),
    )
}

/// Errors that a later try cannot put right.
const FOR_GOOD: [Failure; 5] = [
    || CaptureError::Unsupported("test"),
    || CaptureError::EmptyRegion,
    || windows_error(0x8007_0005), // E_ACCESSDENIED
    || windows_error(0x8007_0057), // E_INVALIDARG
    || windows_error(0x8000_4005), // E_FAIL
];

/// A lost device, a lost session or a closed item: the next try may work.
const FOR_NOW: [Failure; 8] = [
    || CaptureError::Timeout,
    || windows_error(0x887A_0005), // DEVICE_REMOVED
    || windows_error(0x887A_0007), // DEVICE_RESET
    || windows_error(0x887A_0006), // DEVICE_HUNG
    || windows_error(0x887A_0020), // DRIVER_INTERNAL_ERROR
    || windows_error(0x887A_0026), // ACCESS_LOST
    || windows_error(0x887A_0028), // SESSION_DISCONNECTED
    || windows_error(0x8000_0013), // RO_E_CLOSED
];

fn on_top(visible: bool) -> LiquidWindow {
    let win = LiquidWindow::new(visible);
    let raw = HWND(win.hwnd().0 as *mut std::ffi::c_void);
    let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
    // SAFETY: the test's own window.
    unsafe { SetWindowPos(raw, Some(HWND_TOPMOST), 0, 0, 0, 0, flags) }.expect("topmost");
    win
}

fn picture(n: usize) -> BackdropImage {
    BackdropImage::solid([n as u8 * 40, 100, 200])
}

/// What the worker holds, driven by hand.
struct State {
    windows: HashMap<Hwnd, ManagedWindow>,
    global_look: Option<LookParams>,
    transition: LookTransition,
    looks: Looks,
    shared: Arc<RwLock<SharedSnapshot>>,
}

impl State {
    fn new() -> Self {
        Self {
            windows: HashMap::new(),
            global_look: None,
            transition: LookTransition::new(LookParams::default()),
            looks: settings(),
            shared: Arc::default(),
        }
    }

    fn send(&mut self, cmd: EngineCmd) {
        assert!(handle_cmd(
            cmd,
            &mut self.windows,
            &mut self.global_look,
            &mut self.transition,
            &mut self.looks,
            &self.shared,
        ));
    }

    /// The worker publishes the status of a kept window only after each turn.
    fn status(&self, hwnd: Hwnd) -> Option<WindowStatus> {
        let kept = self.windows.get(&hwnd).map(|w| w.status);
        kept.or_else(|| {
            let snap = self.shared.read().expect("lock");
            snap.statuses.get(&hwnd).copied()
        })
    }
}

/// What a window must hold: `(source, mode of its renderer)`; `None`: given up.
type Held = Option<(Option<Picture>, Option<bool>)>;

fn check(state: &State, hwnd: Hwnd, want: &Held, at: &str) {
    let got = state.windows.get(&hwnd).map(|w| {
        let still = w.renderer.as_ref().map(|r| r.mode() == CaptureMode::Still);
        (w.source.clone(), still)
    });
    assert!(got == *want, "{at}: {got:?}, wanted {want:?}");
}

#[test]
fn every_error_gives_the_picture_only_when_it_is_for_good() {
    let win = on_top(true);
    let hwnd = win.hwnd();
    let errors = FOR_GOOD
        .iter()
        .map(|f| (*f, true))
        .chain(FOR_NOW.iter().map(|f| (*f, false)));
    let mut cases = 0;
    for (failure, for_good) in errors {
        for with_fallback in [false, true] {
            let at = format!("{}, fallback {with_fallback}", failure());
            let mut state = State::new();
            state.send(EngineCmd::SetFallbackImage(
                with_fallback.then(|| picture(1)),
            ));
            CAPTURE_FAILS.set(Some(failure));
            state.send(EngineCmd::Attach {
                hwnd,
                options: GlassOptions::default(),
            });
            CAPTURE_FAILS.set(None);
            let want = match (for_good, with_fallback) {
                (true, true) => Some((Some((picture(1), BackdropArea::Window)), Some(true))),
                // Kept, and tried again later.
                (true, false) | (false, _) => Some((None, None)),
            };
            check(&state, hwnd, &want, &at);
            if for_good && !with_fallback {
                assert_eq!(state.status(hwnd), Some(WindowStatus::Fallback), "{at}");
            }
            cases += 1;
        }
    }
    assert_eq!(cases, 26);
}

#[test]
fn any_order_of_commands_leaves_each_window_with_the_right_source() {
    let (shown, hidden) = (on_top(true), on_top(false));
    let never = Hwnd::new(0x7FFF_0001).expect("non-zero");
    let targets = [(shown.hwnd(), 0), (hidden.hwnd(), 1), (never, 2)];
    let failures = [None, Some(FOR_GOOD[2]), Some(FOR_NOW[1])];
    let areas = [
        BackdropArea::Window,
        BackdropArea::Screen(ScreenRect::from_xywh(0, 0, 640, 480)),
    ];

    let mut seed = 0x9E37_79B9_7F4A_7C15_u64;
    let mut below = move |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % n as u64) as usize
    };
    let mut state = State::new();
    let mut fallback: Option<BackdropImage> = None;
    let mut model: [Held; 3] = [None, None, None];
    // Visible attaches seen: captured, fallback, given up, retried, own picture.
    let mut seen = [0u32; 5];
    for step in 0..600 {
        let (hwnd, kind) = targets[below(3)];
        let failure = below(3);
        let options = GlassOptions::default();
        let op = below(5);
        CAPTURE_FAILS.set(failures[failure]);
        match op {
            0 => {
                fallback = (below(3) > 0).then(|| picture(below(4)));
                state.send(EngineCmd::SetFallbackImage(fallback.clone()));
            }
            1 => {
                state.send(EngineCmd::Detach(hwnd));
                model[kind] = None;
                assert_eq!(state.status(hwnd), None);
            }
            2 => {
                let own = (picture(4 + below(2)), areas[below(2)]);
                state.send(EngineCmd::AttachImage {
                    hwnd,
                    picture: own.clone(),
                    options,
                });
                model[kind] = match kind {
                    0 => {
                        seen[4] += 1;
                        Some((Some(own), Some(true)))
                    }
                    1 => Some((Some(own), None)),
                    _ => None,
                };
            }
            _ => {
                state.send(EngineCmd::Attach { hwnd, options });
                model[kind] = match (kind, failure, &fallback) {
                    (1, ..) => Some((None, None)),
                    (2, ..) => None,
                    (_, 0, _) => {
                        seen[0] += 1;
                        Some((None, Some(false)))
                    }
                    (_, 1, Some(image)) => {
                        seen[1] += 1;
                        Some((Some((image.clone(), BackdropArea::Window)), Some(true)))
                    }
                    (_, 1, None) => {
                        seen[2] += 1;
                        Some((None, None))
                    }
                    _ => {
                        seen[3] += 1;
                        Some((None, None))
                    }
                };
            }
        }
        CAPTURE_FAILS.set(None);
        let no_glass = op > 2 && (kind, failure) == (0, 1) && fallback.is_none();
        if no_glass || (op >= 2 && model[kind].is_none()) {
            assert_eq!(state.status(hwnd), Some(WindowStatus::Fallback), "{step}");
        }
        for (hwnd, kind) in targets {
            check(
                &state,
                hwnd,
                &model[kind],
                &format!("step {step}, window {kind}"),
            );
        }
    }
    assert!(seen.iter().all(|&n| n >= 3), "{seen:?}");
}

/// Longer than the gap the worker takes for a sleep, so it rebuilds every window.
fn sleep_then_fail() -> CaptureError {
    thread::sleep(crate::recovery::SLEEP_RESUME_GAP + Duration::from_millis(200));
    CaptureError::Unsupported("test: no capture")
}

#[test]
fn the_worker_rebuilds_each_window_over_its_own_picture_after_sleep() {
    let (tx, rx) = mpsc::channel();
    let shared: Arc<RwLock<SharedSnapshot>> = Arc::default();
    let theirs = Arc::clone(&shared);
    let worker = thread::spawn(move || {
        CAPTURE_FAILS.set(Some(sleep_then_fail));
        run_worker(rx, theirs, PowerPolicy::default(), settings());
    });
    let send = |cmd| tx.send(cmd).expect("worker alive");
    let status = |hwnd| shared.read().expect("lock").statuses.get(&hwnd).copied();
    let frames = || shared.read().expect("lock").metrics.frames_rendered;
    let wait = |what: &str, done: &dyn Fn() -> bool| {
        let until = Instant::now() + Duration::from_secs(30);
        while !done() {
            assert!(Instant::now() < until, "timed out: {what}");
            thread::sleep(Duration::from_millis(10));
        }
    };
    let at_rest = || loop {
        let before = frames();
        thread::sleep(Duration::from_millis(400));
        if frames() == before {
            return before;
        }
    };

    let (kept, own, failing) = (on_top(true), on_top(true), on_top(true));
    let options = GlassOptions::default();
    send(EngineCmd::SetFallbackImage(Some(picture(1))));
    send(EngineCmd::Attach {
        hwnd: kept.hwnd(),
        options,
    });
    send(EngineCmd::AttachImage {
        hwnd: own.hwnd(),
        picture: (picture(2), BackdropArea::Window),
        options,
    });
    let running = |w: &LiquidWindow| status(w.hwnd()) == Some(WindowStatus::Running);
    wait("both attached", &|| running(&kept) && running(&own));
    let before = at_rest();

    // With no fallback left, only the kept sources can bring the two windows back.
    send(EngineCmd::SetFallbackImage(None));
    send(EngineCmd::Attach {
        hwnd: failing.hwnd(),
        options,
    });
    wait("third gives up", &|| {
        status(failing.hwnd()) == Some(WindowStatus::Fallback)
    });
    wait("both drawn again", &|| {
        frames() >= before + 2 && running(&kept) && running(&own)
    });
    at_rest();
    assert!(running(&kept) && running(&own));
    let mode = shared.read().expect("lock").metrics.capture_mode;
    assert_eq!(mode, Some(CaptureMode::Still));

    send(EngineCmd::Shutdown);
    worker.join().expect("worker");
}
