//! A fallback picture for windows that cannot be captured. Capture is broken by
//! `CAPTURE_FAILS`, on the thread that builds the renderer.

use super::tests::{LiquidWindow, liquid_with_presence, settings};
use super::*;
use crate::backdrop::{BackdropArea, BackdropImage};

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{
    HWND_TOPMOST, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetWindowPos,
    ShowWindow,
};

type Failure = Option<fn() -> CaptureError>;

const GONE: Failure = Some(|| CaptureError::Unsupported("test: no capture"));
const LATER: Failure = Some(|| CaptureError::Timeout);

fn red() -> BackdropImage {
    BackdropImage::solid([200, 0, 0])
}

fn blue() -> BackdropImage {
    BackdropImage::solid([0, 0, 200])
}

fn show(win: &LiquidWindow) {
    let raw = HWND(win.hwnd().0 as *mut std::ffi::c_void);
    // SAFETY: the test's own window.
    let _ = unsafe { ShowWindow(raw, SW_SHOWNOACTIVATE) };
}

/// A window no other app covers, so that the engine draws it.
fn on_top(visible: bool) -> LiquidWindow {
    let win = LiquidWindow::new(visible);
    let raw = HWND(win.hwnd().0 as *mut std::ffi::c_void);
    let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
    // SAFETY: the test's own window.
    unsafe { SetWindowPos(raw, Some(HWND_TOPMOST), 0, 0, 0, 0, flags) }.expect("topmost");
    win
}

/// The real worker loop, on a thread where capture fails as `failure` says.
struct Worker {
    tx: Sender<EngineCmd>,
    shared: Arc<RwLock<SharedSnapshot>>,
    thread: Option<JoinHandle<()>>,
}

impl Worker {
    fn start(failure: Failure) -> Self {
        let (tx, rx) = mpsc::channel();
        let shared: Arc<RwLock<SharedSnapshot>> = Arc::default();
        let theirs = Arc::clone(&shared);
        let thread = thread::spawn(move || {
            CAPTURE_FAILS.set(failure);
            run_worker(rx, theirs, PowerPolicy::default(), settings());
        });
        Self {
            tx,
            shared,
            thread: Some(thread),
        }
    }

    fn send(&self, cmd: EngineCmd) {
        self.tx.send(cmd).expect("worker alive");
    }

    fn attach(&self, hwnd: Hwnd) {
        let options = GlassOptions::default();
        self.send(EngineCmd::Attach { hwnd, options });
    }

    fn status(&self, hwnd: Hwnd) -> Option<WindowStatus> {
        self.shared
            .read()
            .expect("lock")
            .statuses
            .get(&hwnd)
            .copied()
    }

    fn mode(&self) -> Option<CaptureMode> {
        self.shared.read().expect("lock").metrics.capture_mode
    }

    /// Waits for `status`, then checks that it lasts past a retry.
    fn settles(&self, hwnd: Hwnd, status: WindowStatus, case: &str) {
        let until = Instant::now() + Duration::from_secs(5);
        while self.status(hwnd) != Some(status) && Instant::now() < until {
            thread::sleep(Duration::from_millis(10));
        }
        thread::sleep(Duration::from_millis(400));
        assert_eq!(self.status(hwnd), Some(status), "{case}");
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        let _ = self.tx.send(EngineCmd::Shutdown);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

#[test]
fn a_window_that_cannot_be_captured_shows_the_fallback_picture() {
    use WindowStatus::{Fallback, Recovering, Running};
    let cases: [(&str, Failure, bool, bool, WindowStatus); 6] = [
        ("shown, picture set", GONE, true, true, Running),
        ("shown, none set", GONE, false, true, Fallback),
        ("hidden then shown, picture set", GONE, true, false, Running),
        (
            "hidden then shown, none set",
            GONE,
            false,
            false,
            Recovering,
        ),
        ("recoverable, shown", LATER, true, true, Recovering),
        (
            "recoverable, hidden then shown",
            LATER,
            true,
            false,
            Recovering,
        ),
    ];
    for (case, failure, with_picture, visible, want) in cases {
        let worker = Worker::start(failure);
        let win = on_top(visible);
        if with_picture {
            worker.send(EngineCmd::SetFallbackImage(Some(red())));
        }
        worker.attach(win.hwnd());
        if !visible {
            thread::sleep(Duration::from_millis(100));
            show(&win);
        }
        worker.settles(win.hwnd(), want, case);
        let still = (want == Running).then_some(CaptureMode::Still);
        assert_eq!(worker.mode(), still, "{case}");
    }
}

#[test]
fn a_fallback_picture_reaches_only_windows_attached_after_it() {
    let worker = Worker::start(GONE);
    let win = on_top(true);
    let hwnd = win.hwnd();

    worker.send(EngineCmd::SetFallbackImage(Some(red())));
    worker.send(EngineCmd::SetFallbackImage(None));
    worker.attach(hwnd);
    worker.settles(hwnd, WindowStatus::Fallback, "cleared before attach");

    worker.send(EngineCmd::SetFallbackImage(Some(red())));
    worker.settles(hwnd, WindowStatus::Fallback, "set after the failure");

    worker.attach(hwnd);
    worker.settles(hwnd, WindowStatus::Running, "attached again");
}

#[test]
fn a_destroyed_window_stays_fallback() {
    let worker = Worker::start(GONE);
    let win = on_top(true);
    let hwnd = win.hwnd();
    drop(win);
    worker.send(EngineCmd::SetFallbackImage(Some(red())));
    worker.attach(hwnd);
    worker.settles(hwnd, WindowStatus::Fallback, "destroyed");
    worker.send(EngineCmd::AttachImage {
        hwnd,
        picture: (red(), BackdropArea::Window),
        options: GlassOptions::default(),
    });
    worker.settles(hwnd, WindowStatus::Fallback, "destroyed, own picture");
}

/// Every rebuild (monitor change, recovery, sleep) goes through this call with
/// the window's kept source.
#[test]
fn a_rebuild_keeps_the_windows_picture() {
    let win = on_top(true);
    let build = |failure: Failure, source: &mut Option<Picture>, fallback| {
        CAPTURE_FAILS.set(failure);
        let built = attach_renderer(
            win.hwnd(),
            GlassOptions::default(),
            LiquidParams::default(),
            GlassEffects::default(),
            &settings(),
            source,
            fallback,
            &[None; MAX_LENSES],
        );
        CAPTURE_FAILS.set(None);
        built.map(|r| r.mode())
    };

    let mut source = None;
    for (failure, fallback) in [(GONE, None), (LATER, Some(red())), (LATER, None)] {
        assert!(build(failure, &mut source, fallback).is_err());
        assert!(source.is_none());
    }
    let still = |r: Result<CaptureMode, CaptureError>| r.expect("picture") == CaptureMode::Still;
    assert!(still(build(GONE, &mut source, Some(red()))));
    let kept = Some((red(), BackdropArea::Window));
    assert!(source == kept);
    for failure in [None, GONE, LATER] {
        for fallback in [None, Some(blue())] {
            assert!(still(build(failure, &mut source, fallback)));
            assert!(source == kept);
        }
    }
}

#[test]
fn attach_image_keeps_the_source_until_the_next_attach() {
    let win = on_top(false);
    let hwnd = win.hwnd();
    let mut windows = HashMap::new();
    let mut global_look = None;
    let mut transition = LookTransition::new(LookParams::default());
    let mut looks = settings();
    let shared = Arc::new(RwLock::new(SharedSnapshot::default()));
    let mut send = |windows: &mut HashMap<Hwnd, ManagedWindow>, cmd| {
        assert!(handle_cmd(
            cmd,
            windows,
            &mut global_look,
            &mut transition,
            &mut looks,
            &shared,
        ));
    };
    let options = GlassOptions::default();
    let area = BackdropArea::Screen(crate::types::ScreenRect::from_xywh(0, 0, 64, 64));
    let look = LookParams::from_preset(GlassPreset::Frosted);
    let liquid = liquid_with_presence(0.3);

    send(&mut windows, EngineCmd::Attach { hwnd, options });
    send(&mut windows, EngineCmd::SetLiquid { hwnd, liquid });
    send(&mut windows, EngineCmd::SetGlobalLook(look));
    let picture = (blue(), area);
    send(
        &mut windows,
        EngineCmd::AttachImage {
            hwnd,
            picture,
            options,
        },
    );
    let win_now = &windows[&hwnd];
    assert!(win_now.source == Some((blue(), area)));
    assert_eq!((win_now.liquid, win_now.options.look), (liquid, look));

    send(&mut windows, EngineCmd::Attach { hwnd, options });
    assert!(windows[&hwnd].source.is_none());
}
