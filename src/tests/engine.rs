use super::*;
use std::sync::atomic::{AtomicIsize, AtomicU32, Ordering::SeqCst};

/// The window whose renderer is never asked and always times out (0 = none).
pub(super) static STARVED: AtomicIsize = AtomicIsize::new(0);
pub(super) static ASKS: AtomicU32 = AtomicU32::new(0);
pub(super) static REBUILDS: AtomicU32 = AtomicU32::new(0);
/// Held by every test that sets the switch above.
pub(super) static SWITCH: std::sync::Mutex<()> = std::sync::Mutex::new(());

pub(super) fn starve(hwnd: Hwnd) -> Option<CaptureError> {
    (STARVED.load(SeqCst) == hwnd.0).then(|| {
        ASKS.fetch_add(1, SeqCst);
        CaptureError::Timeout
    })
}

pub(super) fn count_rebuild(hwnd: Hwnd) {
    if STARVED.load(SeqCst) == hwnd.0 {
        REBUILDS.fetch_add(1, SeqCst);
    }
}

pub(super) type Lenses = [Option<LensSpec>; MAX_LENSES];

/// One command to the worker, from tests that hold its state themselves.
pub(super) fn handle(
    cmd: EngineCmd,
    windows: &mut HashMap<Hwnd, ManagedWindow>,
    global_look: &mut Option<LookParams>,
    transition: &mut LookTransition,
    vibrancy: &mut f32,
    shared: &Arc<RwLock<SharedSnapshot>>,
) -> bool {
    let mut looks = Looks {
        vibrancy: *vibrancy,
        ..settings()
    };
    let goes_on = handle_cmd(cmd, windows, global_look, transition, &mut looks, shared);
    *vibrancy = looks.vibrancy;
    goes_on
}

/// The renderer the worker makes for a window that keeps `lenses`.
pub(super) fn renderer_with(
    hwnd: Hwnd,
    options: GlassOptions,
    lenses: &Lenses,
) -> Result<GlassRenderer, CaptureError> {
    attach_renderer(
        hwnd,
        options,
        LiquidParams::default(),
        GlassEffects::default(),
        &settings(),
        &mut None,
        None,
        lenses,
    )
}

/// The window whose next drawn frame is probed, and the lenses it must hold.
pub(super) static PROBE: std::sync::Mutex<Option<(isize, Lenses)>> = std::sync::Mutex::new(None);
pub(super) static PROBED: std::sync::Mutex<Option<bool>> = std::sync::Mutex::new(None);

pub(super) fn lock<T>(mutex: &std::sync::Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Sets every slot to what it should already be: only a renderer that had exactly
/// these lenses, in place and fully visible, has nothing to animate afterwards.
pub(super) fn drew(hwnd: Hwnd, renderer: Option<&mut GlassRenderer>) {
    let mut probe = lock(&PROBE);
    if probe.is_some_and(|(asked, _)| asked == hwnd.0)
        && let Some(renderer) = renderer
        && let Some((_, want)) = probe.take()
    {
        for (slot, spec) in want.into_iter().enumerate() {
            renderer.set_lens(slot, spec);
        }
        *lock(&PROBED) = Some(!renderer.is_animating());
    }
}

/// A small window of our own, inside a 1024 x 768 screen.
pub(super) struct TestWindow(windows::Win32::Foundation::HWND);

impl TestWindow {
    pub(super) fn hidden() -> Self {
        use windows::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW,
            WS_EX_TOPMOST, WS_POPUP,
        };
        use windows_core::w;
        // SAFETY: A system window class needs no registration; valid parameters.
        let win = unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST,
                w!("STATIC"),
                w!("vitrum-keep-lenses"),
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

    pub(super) fn show(&self) {
        use windows::Win32::UI::WindowsAndMessaging::{SW_SHOWNOACTIVATE, ShowWindow};
        // SAFETY: Our own live window, on its own thread.
        let _ = unsafe { ShowWindow(self.0, SW_SHOWNOACTIVATE) };
    }

    pub(super) fn hwnd(&self) -> Hwnd {
        Hwnd::new(self.0.0 as isize).expect("non-null HWND")
    }
}

impl Drop for TestWindow {
    fn drop(&mut self) {
        // SAFETY: Owned test window.
        let _ = unsafe { windows::Win32::UI::WindowsAndMessaging::DestroyWindow(self.0) };
    }
}

/// Returns once the engine has handled every command sent before: it answers for a
/// window attached after them.
pub(super) fn settle(engine: &GlassEngine) {
    let marker = TestWindow::hidden();
    let hwnd = marker.hwnd();
    let patient = Duration::from_secs(60);
    engine.attach(hwnd, GlassOptions::default());
    assert!(wait_until(patient, || engine.status(hwnd).is_some()));
    engine.detach(hwnd);
    assert!(wait_until(patient, || engine.status(hwnd).is_none()));
}

// Every order of four commands, against a model that is one optional array.
#[test]
fn lenses_are_recorded_for_the_attached_window_only() {
    #[derive(Debug, Clone, Copy)]
    enum Op {
        Set(usize, Option<f32>),
        Snap(usize, Option<f32>),
        Attach,
        Detach,
    }
    const OPS: [Op; 10] = [
        Op::Set(0, Some(1.0)),
        Op::Set(0, None),
        Op::Snap(0, Some(2.0)),
        Op::Snap(0, None),
        Op::Set(MAX_LENSES - 1, Some(3.0)),
        Op::Set(MAX_LENSES, Some(4.0)),
        Op::Snap(usize::MAX, Some(5.0)),
        Op::Set(1, Some(6.0)),
        Op::Attach,
        Op::Detach,
    ];
    let lens = |x: f32| LensSpec::capsule(x, 2.0, 30.0, 20.0);

    let (window, other) = (TestWindow::hidden(), TestWindow::hidden());
    let (hwnd, other) = (window.hwnd(), other.hwnd());
    let mut windows = HashMap::new();
    let mut global_look = None;
    let mut transition = LookTransition::new(LookParams::default());
    let mut vibrancy = 0.0;
    let shared = Arc::new(RwLock::new(SharedSnapshot::default()));
    let mut send = |windows: &mut HashMap<Hwnd, ManagedWindow>, cmd| {
        handle(
            cmd,
            windows,
            &mut global_look,
            &mut transition,
            &mut vibrancy,
            &shared,
        )
    };
    let attach = |hwnd| EngineCmd::Attach {
        hwnd,
        options: GlassOptions::default(),
    };
    send(&mut windows, attach(other));
    let spec = Some(lens(9.0));
    send(
        &mut windows,
        EngineCmd::SetLens {
            hwnd: other,
            slot: 0,
            spec,
        },
    );
    let mut others: Lenses = [None; MAX_LENSES];
    others[0] = spec;

    for case in 0..OPS.len().pow(4) {
        send(&mut windows, EngineCmd::Detach(hwnd));
        let mut model: Option<Lenses> = None;
        let ops = [0, 1, 2, 3].map(|i| OPS[case / OPS.len().pow(i) % OPS.len()]);
        for op in ops {
            let cmd = match op {
                Op::Set(slot, x) => EngineCmd::SetLens {
                    hwnd,
                    slot,
                    spec: x.map(lens),
                },
                Op::Snap(slot, x) => EngineCmd::SetLensSnapped {
                    hwnd,
                    slot,
                    spec: x.map(lens),
                },
                Op::Attach => attach(hwnd),
                Op::Detach => EngineCmd::Detach(hwnd),
            };
            send(&mut windows, cmd);
            match op {
                Op::Set(slot, x) | Op::Snap(slot, x) => {
                    if let Some(kept) = model.as_mut().and_then(|m| m.get_mut(slot)) {
                        *kept = x.map(lens);
                    }
                }
                Op::Attach => model = Some([None; MAX_LENSES]),
                Op::Detach => model = None,
            }
            assert_eq!(windows.get(&hwnd).map(|w| w.lenses), model, "{ops:?}");
            assert_eq!(windows[&other].lenses, others, "{ops:?}");
        }
    }
}

// One test for all scenes: they share the switches above. Waits are generous because
// Windows can hold up a capture.
#[test]
fn every_renderer_draws_with_the_recorded_lenses() {
    let _switch = lock(&SWITCH);
    let patient = Duration::from_secs(60);
    let lens = |x: f32| LensSpec::capsule(x, 10.0, 30.0, 20.0);
    let probe = |hwnd: Hwnd, want: Lenses| {
        *lock(&PROBED) = None;
        *lock(&PROBE) = Some((hwnd.0, want));
    };
    let probed = || {
        assert!(wait_until(patient, || lock(&PROBED).is_some()), "no frame");
        *lock(&PROBED)
    };
    let mut want: Lenses = [None; MAX_LENSES];
    want[0] = Some(lens(5.0));
    want[2] = Some(lens(40.0));
    want[MAX_LENSES - 1] = Some(lens(80.0));

    // Set while there is no renderer: the first frame has them, snapped.
    let window = TestWindow::hidden();
    let hwnd = window.hwnd();
    let engine = GlassEngine::default();
    engine.attach(hwnd, GlassOptions::default());
    assert!(wait_until(patient, || engine.status(hwnd).is_some()));
    engine.set_lens(hwnd, 0, Some(lens(60.0)));
    engine.set_lens(hwnd, 0, want[0]);
    engine.set_lens(hwnd, 1, Some(lens(20.0)));
    engine.set_lens(hwnd, 1, None);
    engine.set_lens_snapped(hwnd, 2, want[2]);
    engine.set_lens(hwnd, 3, Some(lens(20.0)));
    engine.set_lens_snapped(hwnd, 3, None);
    engine.set_lens(hwnd, MAX_LENSES - 1, want[MAX_LENSES - 1]);
    engine.set_lens(hwnd, MAX_LENSES, Some(lens(20.0)));
    settle(&engine);
    probe(hwnd, want);
    window.show();
    // Without WGC (headless runner) nothing is ever drawn: skip.
    if !wait_until(patient, || lock(&PROBED).is_some()) {
        assert_eq!(engine.metrics().frames_rendered, 0);
        return;
    }
    assert_eq!(probed(), Some(true), "first frame");

    // A renderer the loop makes anew, after a change and a removal.
    STARVED.store(hwnd.0, SeqCst);
    REBUILDS.store(0, SeqCst);
    want[0] = Some(lens(50.0));
    want[2] = None;
    engine.set_lens(hwnd, 0, want[0]);
    engine.set_lens(hwnd, 2, None);
    assert!(wait_until(patient, || REBUILDS.load(SeqCst) > 0));
    probe(hwnd, want);
    STARVED.store(0, SeqCst);
    assert_eq!(probed(), Some(true), "rebuilt renderer");
    drop(engine);

    // Set right after the attach of a shown window.
    let engine = GlassEngine::default();
    engine.attach(hwnd, GlassOptions::default());
    for (slot, spec) in want.into_iter().enumerate() {
        engine.set_lens_snapped(hwnd, slot, spec);
    }
    assert!(wait_until(patient, || engine.metrics().frames_rendered > 0));
    settle(&engine);
    probe(hwnd, want);
    engine.set_cursor(hwnd, Some([10.0, 10.0]));
    assert_eq!(probed(), Some(true), "attached renderer");

    // A new attach is a new start.
    engine.attach(hwnd, GlassOptions::default());
    settle(&engine);
    probe(hwnd, [None; MAX_LENSES]);
    engine.set_cursor(hwnd, Some([20.0, 10.0]));
    assert_eq!(probed(), Some(true), "attached again");
}

#[test]
fn only_a_timeout_younger_than_the_limit_keeps_the_renderer() {
    let errors = [
        (CaptureError::Timeout, true),
        (CaptureError::EmptyRegion, false),
        (CaptureError::Unsupported("x"), false),
        (CaptureError::win("x", windows_core::Error::empty()), false),
    ];
    for (ms, early) in [
        (0, true),
        (20, true),
        (2999, true),
        (3000, false),
        (10_000, false),
    ] {
        for (err, is_timeout) in &errors {
            assert_eq!(
                keep_waiting(err, Duration::from_millis(ms)),
                early && *is_timeout,
                "{err} after {ms} ms"
            );
        }
    }
}

pub(super) fn wait_until(limit: Duration, mut done: impl FnMut() -> bool) -> bool {
    let start = Instant::now();
    while !done() {
        if start.elapsed() > limit {
            return false;
        }
        thread::sleep(Duration::from_millis(5));
    }
    true
}

// One test for all three scenes: they share the switch above.
#[test]
fn loop_waits_for_a_first_frame_before_it_rebuilds() {
    let _switch = SWITCH
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, SW_HIDE, SW_SHOWNOACTIVATE, ShowWindow, WS_EX_NOACTIVATE,
        WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP, WS_VISIBLE,
    };
    use windows_core::w;

    // SAFETY: A system window class needs no registration; valid parameters.
    let win = unsafe {
        CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST,
            w!("STATIC"),
            w!("vitrum-first-frame"),
            WS_POPUP | WS_VISIBLE,
            400,
            300,
            120,
            80,
            None,
            None,
            None,
            None,
        )
    }
    .expect("create test HWND");
    let hwnd = Hwnd::new(win.0 as isize).expect("non-null HWND");

    // An engine with the window starved, returned once the loop has asked for a frame.
    let starved_engine = || {
        STARVED.store(hwnd.0, SeqCst);
        ASKS.store(0, SeqCst);
        REBUILDS.store(0, SeqCst);
        let engine = GlassEngine::default();
        engine.attach(hwnd, GlassOptions::default());
        wait_until(Duration::from_secs(20), || ASKS.load(SeqCst) > 0).then_some(engine)
    };

    // 1 s: same renderer, paced asks. 3 s: exactly one new renderer.
    // Without WGC (headless runner) nothing is ever asked: skip.
    let Some(engine) = starved_engine() else {
        return;
    };
    let asked = Instant::now();
    thread::sleep(Duration::from_secs(1));
    let asks = ASKS.load(SeqCst);
    assert_eq!(REBUILDS.load(SeqCst), 0, "rebuilt within 1 s");
    let span = asked.elapsed();
    // Only spinning is a fault here; a loaded machine may manage very few turns.
    assert!(
        asks >= 1 && f64::from(asks) <= 260.0 * span.as_secs_f64(),
        "{asks} turns in {span:?}"
    );
    assert_eq!(engine.status(hwnd), Some(WindowStatus::Running));
    assert_eq!(engine.metrics().frames_rendered, 0);
    assert!(wait_until(Duration::from_secs(8), || REBUILDS.load(SeqCst) > 0));
    assert!(asked.elapsed() >= Duration::from_millis(2900));
    thread::sleep(Duration::from_secs(1));
    assert_eq!(REBUILDS.load(SeqCst), 1);
    engine.detach(hwnd);
    assert!(wait_until(Duration::from_secs(2), || engine
        .status(hwnd)
        .is_none()));
    drop(engine);

    // A frame that comes after 1 s is drawn by the same renderer.
    let engine = starved_engine().expect("WGC worked above");
    thread::sleep(Duration::from_secs(1));
    STARVED.store(0, SeqCst);
    assert!(wait_until(Duration::from_secs(20), || {
        engine.metrics().frames_rendered > 0
    }));
    assert_eq!(engine.status(hwnd), Some(WindowStatus::Running));
    drop(engine);

    // Hidden for longer than the limit, then shown: not Paused, and hidden time is free.
    let engine = starved_engine().expect("WGC worked above");
    // SAFETY: Our own live window, on its own thread.
    let _ = unsafe { ShowWindow(win, SW_HIDE) };
    assert!(wait_until(Duration::from_secs(20), || {
        matches!(engine.status(hwnd), Some(WindowStatus::Paused(_)))
    }));
    thread::sleep(Duration::from_millis(3200));
    // SAFETY: As above.
    let _ = unsafe { ShowWindow(win, SW_SHOWNOACTIVATE) };
    assert!(wait_until(Duration::from_secs(20), || {
        engine.status(hwnd) == Some(WindowStatus::Recovering)
    }));
    thread::sleep(Duration::from_secs(1));
    assert_eq!(REBUILDS.load(SeqCst), 0, "hidden time was counted");
    let stopping = Instant::now();
    drop(engine);
    // 2 s: far under the 3 s a stop that waited out the limit would take, with room
    // for renderer teardown on a slow CI machine.
    assert!(stopping.elapsed() < Duration::from_secs(2));
    STARVED.store(0, SeqCst);
    // SAFETY: Owned test window.
    let _ = unsafe { DestroyWindow(win) };
}

#[test]
fn engine_starts_handles_invalid_hwnd_gracefully_and_shuts_down_cleanly() {
    let engine = GlassEngine::default();
    let bogus = Hwnd::new(0x7FFF_0009).expect("non-zero");
    engine.attach(bogus, GlassOptions::default());
    std::thread::sleep(Duration::from_millis(80));
    // Invalid HWND falls back safely instead of panicking.
    let status = engine.status(bogus);
    assert!(matches!(status, Some(WindowStatus::Fallback) | None));
    engine.detach(bogus);
    drop(engine);
}
#[test]
fn engine_reattach_drops_existing_dcomp_target_before_creating_new_one() {
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, RegisterClassW, SW_SHOWNOACTIVATE,
        ShowWindow, WNDCLASSW, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW,
        WS_POPUP, WS_VISIBLE,
    };
    use windows_core::w;

    unsafe extern "system" fn test_wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        // SAFETY: Forwards messages to DefWindowProcW.
        unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
    }

    struct OwnedWindow(HWND);
    impl Drop for OwnedWindow {
        fn drop(&mut self) {
            if !self.0.0.is_null() {
                // SAFETY: Owned test window handle.
                let _ = unsafe { DestroyWindow(self.0) };
            }
        }
    }

    // SAFETY: Current executable module handle.
    let hinstance = unsafe { GetModuleHandleW(None) }.expect("module handle");
    let class_name = w!("VitrumEngineReattachRegression");
    // SAFETY: Registering minimal test window class.
    unsafe {
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(test_wnd_proc),
            hInstance: hinstance.into(),
            lpszClassName: class_name,
            ..Default::default()
        });
    }
    // SAFETY: Creating a small DirectComposition host window.
    let win = OwnedWindow(
        unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP,
                class_name,
                w!("vitrum-engine-reattach"),
                WS_POPUP | WS_VISIBLE,
                100,
                100,
                120,
                80,
                None,
                None,
                Some(hinstance.into()),
                None,
            )
        }
        .expect("create test HWND"),
    );
    // SAFETY: Show without activating.
    unsafe {
        let _ = ShowWindow(win.0, SW_SHOWNOACTIVATE);
    }

    let hwnd = Hwnd::new(win.0.0 as isize).expect("non-null HWND");
    let mut windows = HashMap::new();
    let mut global_look = None;
    let mut look_transition = LookTransition::new(LookParams::default());
    let mut looks = settings();
    let shared = Arc::new(RwLock::new(SharedSnapshot::default()));

    let opts_liquid = GlassOptions {
        look: LookParams::from_preset(GlassPreset::Liquid),
        ..Default::default()
    };
    handle_cmd(
        EngineCmd::Attach {
            hwnd,
            options: opts_liquid,
        },
        &mut windows,
        &mut global_look,
        &mut look_transition,
        &mut looks,
        &shared,
    );

    // If WGC is unavailable on a headless CI runner, skip the live re-attach assertion.
    if windows.get(&hwnd).is_none_or(|win| win.renderer.is_none()) {
        return;
    }

    let opts_frosted = GlassOptions {
        look: LookParams::from_preset(GlassPreset::Frosted),
        ..Default::default()
    };
    handle_cmd(
        EngineCmd::Attach {
            hwnd,
            options: opts_frosted,
        },
        &mut windows,
        &mut global_look,
        &mut look_transition,
        &mut looks,
        &shared,
    );

    let status = shared
        .read()
        .ok()
        .and_then(|s| s.statuses.get(&hwnd).copied());
    assert_ne!(
        status,
        Some(WindowStatus::Fallback),
        "re-attaching same HWND failed with DCOMPOSITION_ERROR_WINDOW_ALREADY_COMPOSED"
    );
    let managed = windows.get(&hwnd).expect("window still attached");
    assert!(managed.renderer.is_some(), "re-attaching same HWND failed");
    assert_eq!(managed.options.look, opts_frosted.look);
}

#[test]
fn hidden_window_attach_is_deferred_until_shown() {
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, RegisterClassW, WNDCLASSW,
        WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_POPUP,
    };
    use windows_core::w;

    unsafe extern "system" fn test_wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        // SAFETY: Forwards messages to DefWindowProcW.
        unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
    }

    struct OwnedWindow(HWND);
    impl Drop for OwnedWindow {
        fn drop(&mut self) {
            if !self.0.0.is_null() {
                // SAFETY: Owned test window handle.
                let _ = unsafe { DestroyWindow(self.0) };
            }
        }
    }

    // SAFETY: Current executable module handle.
    let hinstance = unsafe { GetModuleHandleW(None) }.expect("module handle");
    let class_name = w!("VitrumDeferredAttachRegression");
    // SAFETY: Registering minimal test window class.
    unsafe {
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(test_wnd_proc),
            hInstance: hinstance.into(),
            lpszClassName: class_name,
            ..Default::default()
        });
    }
    // Create WITHOUT WS_VISIBLE (mimics GPUI open_window calling set_background_appearance before ShowWindow).
    // SAFETY: Valid Win32 parameters for test window creation.
    let win = OwnedWindow(
        unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP,
                class_name,
                w!("vitrum-hidden-attach"),
                WS_POPUP,
                100,
                100,
                120,
                80,
                None,
                None,
                Some(hinstance.into()),
                None,
            )
        }
        .expect("create hidden test HWND"),
    );
    let hwnd = Hwnd::new(win.0.0 as isize).expect("non-null HWND");
    let mut windows = HashMap::new();
    let mut global_look = None;
    let mut look_transition = LookTransition::new(LookParams::default());
    let mut looks = settings();
    let shared = Arc::new(RwLock::new(SharedSnapshot::default()));

    handle_cmd(
        EngineCmd::Attach {
            hwnd,
            options: GlassOptions::default(),
        },
        &mut windows,
        &mut global_look,
        &mut look_transition,
        &mut looks,
        &shared,
    );

    let managed = windows.get(&hwnd).expect("hidden window queued");
    assert!(managed.renderer.is_none());
    assert!(managed.next_recovery_at.is_some());
    assert_eq!(
        managed.status,
        WindowStatus::Paused(crate::visibility::WindowVisibility::Hidden)
    );
}

/// A small DirectComposition host window, destroyed on drop.
pub(super) struct LiquidWindow(pub(super) windows::Win32::Foundation::HWND);

impl LiquidWindow {
    pub(super) fn new(visible: bool) -> Self {
        use windows::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, SW_SHOWNOACTIVATE, ShowWindow, WS_EX_NOACTIVATE,
            WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_POPUP,
        };
        // SAFETY: The system `STATIC` class needs no registration; no handle is passed in.
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP,
                windows_core::w!("STATIC"),
                windows_core::w!("vitrum-engine-liquid"),
                WS_POPUP,
                100,
                100,
                120,
                80,
                None,
                None,
                None,
                None,
            )
        }
        .expect("create test HWND");
        if visible {
            // SAFETY: Owned window, shown without activating.
            let _ = unsafe { ShowWindow(hwnd, SW_SHOWNOACTIVATE) };
        }
        Self(hwnd)
    }

    pub(super) fn hwnd(&self) -> Hwnd {
        Hwnd::new(self.0.0 as isize).expect("non-null HWND")
    }
}

impl Drop for LiquidWindow {
    fn drop(&mut self) {
        // SAFETY: Owned test window handle.
        let _ = unsafe { windows::Win32::UI::WindowsAndMessaging::DestroyWindow(self.0) };
    }
}

pub(super) fn liquid_with_presence(presence: f32) -> LiquidParams {
    LiquidParams {
        presence,
        merge_px: 12.0,
        ..Default::default()
    }
}

#[test]
fn liquid_is_stored_per_window_and_survives_reattach() {
    for visible in [false, true] {
        let (win, other) = (LiquidWindow::new(visible), LiquidWindow::new(false));
        let (hwnd, other) = (win.hwnd(), other.hwnd());
        let mut windows = HashMap::new();
        let mut global_look = None;
        let mut look_transition = LookTransition::new(LookParams::default());
        let mut looks = settings();
        let shared = Arc::new(RwLock::new(SharedSnapshot::default()));
        let mut send = |windows: &mut HashMap<Hwnd, ManagedWindow>, cmd| {
            assert!(handle_cmd(
                cmd,
                windows,
                &mut global_look,
                &mut look_transition,
                &mut looks,
                &shared,
            ));
        };
        let attach = |hwnd| EngineCmd::Attach {
            hwnd,
            options: GlassOptions::default(),
        };
        let set = |hwnd, liquid| EngineCmd::SetLiquid { hwnd, liquid };

        // Unknown window: ignored, and nothing is remembered for a later attach.
        send(&mut windows, set(hwnd, liquid_with_presence(0.3)));
        assert!(windows.is_empty());
        send(&mut windows, attach(hwnd));
        send(&mut windows, attach(other));
        // Without WGC on a headless runner a visible window may not attach.
        if !windows.contains_key(&hwnd) {
            eprintln!("SKIP visible={visible}: capture unavailable");
            continue;
        }
        assert_eq!(windows[&hwnd].liquid, LiquidParams::default());

        for liquid in [liquid_with_presence(0.3), liquid_with_presence(0.0)] {
            let status = windows[&hwnd].status;
            send(&mut windows, set(hwnd, liquid));
            assert_eq!(windows[&hwnd].liquid, liquid);
            assert_eq!(windows[&hwnd].status, status);
            assert_eq!(windows[&hwnd].options, GlassOptions::default());
            assert_eq!(windows[&other].liquid, LiquidParams::default());

            send(&mut windows, attach(hwnd));
            assert_eq!(windows[&hwnd].liquid, liquid, "kept on re-attach");
        }

        send(&mut windows, EngineCmd::Detach(hwnd));
        send(&mut windows, attach(hwnd));
        assert_eq!(windows[&hwnd].liquid, LiquidParams::default());
    }
}

/// The renderer hides its values, so this draws one frame: from then on
/// `set_liquid` animates exactly when the presence differs from the held one.
#[test]
fn attach_renderer_hands_liquid_to_the_new_renderer() {
    let win = LiquidWindow::new(true);
    for presence in [0.3, 0.0, 1.0] {
        let liquid = liquid_with_presence(presence);
        let Ok(mut renderer) = attach_renderer(
            win.hwnd(),
            GlassOptions::default(),
            liquid,
            GlassEffects::default(),
            &settings(),
            &mut None,
            None,
            &[None; MAX_LENSES],
        ) else {
            eprintln!("SKIP presence={presence}: capture unavailable");
            return;
        };
        assert!(!renderer.is_animating(), "snapped before the first frame");
        let drawn = (0..50).any(|_| {
            matches!(
                renderer.render_frame(Some(Duration::from_millis(100))),
                Ok(true)
            )
        });
        if !drawn {
            eprintln!("SKIP presence={presence}: no frame arrived");
            return;
        }
        renderer.set_liquid(liquid);
        assert!(!renderer.is_animating(), "renderer lacks the value");
        renderer.set_liquid(liquid_with_presence((presence - 0.5).abs()));
        assert!(renderer.is_animating(), "probe cannot see a change");
    }
}

/// Draws the frame after which a renderer springs presence instead of snapping.
pub(super) fn draw_first_frame(renderer: &mut GlassRenderer) -> bool {
    (0..50).any(|_| {
        matches!(
            renderer.render_frame(Some(Duration::from_millis(100))),
            Ok(true)
        )
    })
}

#[test]
fn set_liquid_and_reattach_reach_the_live_renderer() {
    let win = LiquidWindow::new(true);
    let hwnd = win.hwnd();
    let mut windows = HashMap::new();
    let mut global_look = None;
    let mut look_transition = LookTransition::new(LookParams::default());
    let mut looks = settings();
    let shared = Arc::new(RwLock::new(SharedSnapshot::default()));
    let mut send = |windows: &mut HashMap<Hwnd, ManagedWindow>, cmd| {
        handle_cmd(
            cmd,
            windows,
            &mut global_look,
            &mut look_transition,
            &mut looks,
            &shared,
        );
    };
    let attach = || EngineCmd::Attach {
        hwnd,
        options: GlassOptions::default(),
    };
    let set = |presence| EngineCmd::SetLiquid {
        hwnd,
        liquid: liquid_with_presence(presence),
    };

    send(&mut windows, attach());
    let live = |w: &mut HashMap<Hwnd, ManagedWindow>| {
        let renderer = w.get_mut(&hwnd)?.renderer.as_mut()?;
        draw_first_frame(renderer).then_some(())
    };
    if live(&mut windows).is_none() {
        eprintln!("SKIP: capture unavailable");
        return;
    }
    let animating =
        |w: &HashMap<Hwnd, ManagedWindow>| w[&hwnd].renderer.as_ref().expect("live").is_animating();
    send(&mut windows, set(0.3));
    assert!(animating(&windows), "live renderer did not get the value");

    send(&mut windows, attach());
    assert!(!animating(&windows), "new renderer snaps");
    if live(&mut windows).is_none() {
        eprintln!("SKIP: no frame after re-attach");
        return;
    }
    send(&mut windows, set(0.3));
    assert!(!animating(&windows), "re-attached renderer lacks the value");
    send(&mut windows, set(0.8));
    assert!(animating(&windows));
}

fn send(windows: &mut HashMap<Hwnd, ManagedWindow>, cmd: EngineCmd) {
    assert!(handle(
        cmd,
        windows,
        &mut None,
        &mut LookTransition::new(LookParams::default()),
        &mut 0.0,
        &Arc::default(),
    ));
}

fn attach_cmd(hwnd: Hwnd) -> EngineCmd {
    EngineCmd::Attach {
        hwnd,
        options: GlassOptions::default(),
    }
}

fn set_effects_cmd(hwnd: Hwnd, effects: GlassEffects) -> EngineCmd {
    EngineCmd::SetEffects { hwnd, effects }
}

#[test]
fn effects_are_stored_raw_per_window_until_detach() {
    let hostile = GlassEffects {
        film: f32::NAN,
        film_nm: -1.0,
        film_variation: f32::INFINITY,
        caustics: 9.0,
        caustic_scale_px: 0.0,
        grain_motion: true,
        speed: f32::NEG_INFINITY,
    };
    // NaN is never equal to itself.
    let text = |e: GlassEffects| format!("{e:?}");
    for visible in [false, true] {
        let (win, other) = (LiquidWindow::new(visible), LiquidWindow::new(false));
        let (hwnd, other) = (win.hwnd(), other.hwnd());
        let mut windows = HashMap::new();

        send(&mut windows, set_effects_cmd(hwnd, GlassEffects::PEARL));
        assert!(windows.is_empty(), "unknown window");
        send(&mut windows, attach_cmd(hwnd));
        send(&mut windows, attach_cmd(other));
        if !windows.contains_key(&hwnd) {
            eprintln!("SKIP visible={visible}: capture unavailable");
            continue;
        }
        assert_eq!(windows[&hwnd].effects, GlassEffects::default());

        let liquid = liquid_with_presence(0.3);
        send(&mut windows, EngineCmd::SetLiquid { hwnd, liquid });
        for effects in [
            GlassEffects::PEARL,
            GlassEffects::POOL,
            hostile,
            GlassEffects::default(),
            GlassEffects::OIL_SLICK,
        ] {
            let status = windows[&hwnd].status;
            send(&mut windows, set_effects_cmd(hwnd, effects));
            assert_eq!(text(windows[&hwnd].effects), text(effects));
            assert_eq!(windows[&hwnd].status, status);
            assert_eq!(windows[&hwnd].options, GlassOptions::default());
            assert_eq!(windows[&hwnd].liquid, liquid);
            assert_eq!(windows[&other].effects, GlassEffects::default());

            send(&mut windows, attach_cmd(hwnd));
            assert_eq!(text(windows[&hwnd].effects), text(effects), "re-attach");
            assert_eq!(windows[&hwnd].liquid, liquid);
        }
        send(
            &mut windows,
            EngineCmd::SetLiquid {
                hwnd,
                liquid: LiquidParams::default(),
            },
        );
        assert_eq!(windows[&hwnd].effects, GlassEffects::OIL_SLICK);

        send(&mut windows, EngineCmd::Detach(hwnd));
        send(&mut windows, set_effects_cmd(hwnd, GlassEffects::PEARL));
        send(&mut windows, attach_cmd(hwnd));
        assert_eq!(windows[&hwnd].effects, GlassEffects::default());
    }
}

/// The renderer hides its values, but handing it the one it holds leaves it
/// clean, so it skips the next frame; any other value makes it draw. A stray
/// capture frame draws too, hence the fresh tries. `prepare` returns whether
/// its renderer has drawn a first frame; `None`: no capture.
fn renderer_holds(
    hwnd: Hwnd,
    expected: GlassEffects,
    tries: u32,
    prepare: impl Fn(&mut HashMap<Hwnd, ManagedWindow>) -> bool,
) -> Option<bool> {
    for _ in 0..tries {
        let mut windows = HashMap::new();
        if !prepare(&mut windows) {
            return None;
        }
        let renderer = windows.get_mut(&hwnd)?.renderer.as_mut()?;
        if !(0..50).any(|_| matches!(renderer.render_frame(None), Ok(false))) {
            return None;
        }
        renderer.set_effects(expected);
        if matches!(renderer.render_frame(None), Ok(false)) {
            return Some(true);
        }
    }
    Some(false)
}

#[test]
fn set_effects_reaches_live_and_new_renderers() {
    let win = LiquidWindow::new(true);
    let hwnd = win.hwnd();
    let drawn = |w: &mut HashMap<Hwnd, ManagedWindow>| {
        w.get_mut(&hwnd)
            .and_then(|w| w.renderer.as_mut())
            .is_some_and(draw_first_frame)
    };
    // Still effects: moving ones would draw by themselves.
    for effects in [
        GlassEffects::PEARL,
        GlassEffects::SOAP_FILM,
        GlassEffects {
            film: 5.0,
            caustics: f32::NAN,
            ..GlassEffects::OIL_SLICK
        },
    ] {
        let live = |w: &mut HashMap<Hwnd, ManagedWindow>| {
            send(w, attach_cmd(hwnd));
            let ready = drawn(w);
            send(w, set_effects_cmd(hwnd, effects));
            ready
        };
        let rebuilt = |w: &mut HashMap<Hwnd, ManagedWindow>| {
            send(w, attach_cmd(hwnd));
            send(w, set_effects_cmd(hwnd, effects));
            send(w, attach_cmd(hwnd));
            drawn(w)
        };
        let Some(on_live) = renderer_holds(hwnd, effects, 20, live) else {
            eprintln!("SKIP: capture unavailable");
            return;
        };
        assert!(on_live, "live renderer lacks {effects:?}");
        // The live probe ran, so capture works and these may not skip.
        assert_eq!(
            renderer_holds(hwnd, effects, 20, rebuilt),
            Some(true),
            "new renderer lacks {effects:?}"
        );
        assert_eq!(
            renderer_holds(hwnd, GlassEffects::default(), 3, live),
            Some(false),
            "probe cannot see a difference"
        );
    }
}

/// Any order of commands against a plain model: the last value set since
/// the window was attached. Hidden windows, so no renderer is built.
#[test]
fn any_command_sequence_keeps_each_windows_effects() {
    let owned = [0; 3].map(|_| LiquidWindow::new(false));
    let ids = owned.each_ref().map(LiquidWindow::hwnd);
    let values = [
        GlassEffects::default(),
        GlassEffects::PEARL,
        GlassEffects::FILM_GRAIN,
        GlassEffects {
            film: f32::NAN,
            speed: f32::INFINITY,
            ..GlassEffects::POOL
        },
    ];
    let mut windows = HashMap::new();
    let mut model = HashMap::new();
    let mut seed: u64 = 1;
    let mut ran = [0; 7];
    for step in 0..4000 {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        let pick = |n: usize| (seed >> 33) as usize % n;
        let hwnd = ids[pick(3)];
        let value = values[(seed >> 17) as usize % values.len()];
        let op = (seed >> 49) as usize % ran.len();
        ran[op] += 1;
        let cmd = match op {
            0 => {
                model.entry(hwnd).or_insert_with(GlassEffects::default);
                attach_cmd(hwnd)
            }
            1 => {
                model.remove(&hwnd);
                EngineCmd::Detach(hwnd)
            }
            2 => {
                model.entry(hwnd).and_modify(|e| *e = value);
                set_effects_cmd(hwnd, value)
            }
            3 => EngineCmd::SetLiquid {
                hwnd,
                liquid: liquid_with_presence(0.5),
            },
            4 => EngineCmd::SetWindowOptions {
                hwnd,
                options: GlassOptions::default(),
            },
            5 => EngineCmd::SetGlobalLook(LookParams::from_preset(GlassPreset::Liquid)),
            _ => EngineCmd::SetVibrancy(0.5),
        };
        send(&mut windows, cmd);
        assert_eq!(windows.len(), model.len(), "step {step}");
        for (hwnd, want) in &model {
            let got = windows[hwnd].effects;
            assert_eq!(format!("{got:?}"), format!("{want:?}"), "step {step}");
        }
    }
    assert!(ran.iter().all(|&n| n > 400), "{ran:?}");
}

/// Following on, with settings that leave every pane glass.
pub(super) fn settings() -> Looks {
    Looks {
        vibrancy: 0.0,
        follow: true,
        prefs: SystemGlassPrefs::default(),
        window_rgb: WINDOW_RGB,
        text_rgb: [1.0; 3],
    }
}

pub(super) const WINDOW_RGB: [f32; 3] = [0.1, 0.2, 0.3];

#[test]
fn metrics_retains_capture_mode_when_all_windows_pace_skip() {
    let mut collector = MetricsCollector::default();
    collector.update_state(1, Some(CaptureMode::Session), 30);
    assert_eq!(
        collector.snapshot().capture_mode,
        Some(CaptureMode::Session)
    );
}

#[test]
fn last_drawn_frame_is_read_exactly_once() {
    for drawn in 1..=20_u64 {
        let mut rule = SampleRule::default();
        assert!(!rule.idle(QUIET_GAP), "nothing drawn yet");
        let mut last_read = false;
        for frame in 1..=drawn {
            last_read = rule.drawn(frame);
            if last_read {
                rule.read();
            }
        }
        let idle = (0..10).filter(|_| rule.idle(QUIET_GAP)).count();
        assert_eq!(usize::from(last_read) + idle, 1, "after {drawn} frames");
        rule.drawn(drawn + 1);
        assert!(rule.idle(QUIET_GAP), "a later frame is unread again");
    }
}

#[test]
fn idle_read_waits_for_the_quiet_gap() {
    for (ms, read) in [
        (0, false),
        (42, false),
        (99, false),
        (100, true),
        (5000, true),
    ] {
        let mut rule = SampleRule::default();
        rule.drawn(2);
        assert_eq!(rule.idle(Duration::from_millis(ms)), read, "{ms} ms");
        // Too early keeps the frame unread; a read attempt uses it up.
        assert_eq!(rule.idle(QUIET_GAP), !read, "{ms} ms");
    }
}

#[test]
fn continuous_drawing_keeps_the_cadence() {
    // Frame spacing and idle ticks between two frames: 60 fps, and 24 fps with 30 Hz ticks.
    for (frame_ms, ticks) in [(16, 0), (42, 1), (99, 8)] {
        let mut rule = SampleRule::default();
        let mut read_on = Vec::new();
        for frame in 1..=40_u64 {
            if rule.drawn(frame) {
                rule.read();
                read_on.push(frame);
            }
            for tick in 1..=ticks {
                let since = Duration::from_millis(frame_ms * tick / ticks);
                assert!(!rule.idle(since), "frame {frame}");
            }
        }
        assert_eq!(read_on, [1, 8, 16, 24, 32, 40], "{frame_ms} ms");
    }
}

#[test]
fn failed_read_is_retried_at_most_once_per_drawn_frame() {
    for frame in [1, 2, 8, 9] {
        let mut rule = SampleRule::default();
        // `read` is never called: every attempt fails.
        rule.drawn(frame);
        let retries = (0..10).filter(|_| rule.idle(QUIET_GAP)).count();
        assert_eq!(retries, 1, "frame {frame}");
    }
}

/// Draws one frame after a backdrop change, then runs rule, tracker and vibrancy until no
/// further frame is drawn. Returns the number of samples and the final reading.
fn read_until_still(
    from: u8,
    to: u8,
    look: LookParams,
    vibrancy: f32,
    cap: usize,
) -> (usize, BackdropReading) {
    let mut tracker = BackdropTracker::default();
    let first = tracker.ingest_bgra(&[from, from, from, 255]);
    let mut luma = first.luma;
    let mut effective = apply_vibrancy(look, first, vibrancy);
    let mut rule = SampleRule::default();
    let (mut frame, mut samples, mut dirty) = (1, 0, true);
    while dirty && samples < cap {
        frame += 1;
        let mut due = rule.drawn(frame);
        if !due {
            due = rule.idle(QUIET_GAP);
        }
        assert!(due, "a drawn frame is read by cadence or on idle");
        rule.read();
        samples += 1;
        let reading = tracker.ingest_bgra(&[to, to, to, 255]);
        dirty = false;
        // Same gate as `GlassRenderer::set_backdrop_luma`, which needs a window.
        if (luma - reading.luma).abs() > 0.005 {
            luma = reading.luma;
            dirty = true;
        }
        let next = apply_vibrancy(look, reading, vibrancy);
        dirty |= next != effective;
        effective = next;
    }
    assert!(!dirty, "still drawing after {samples} samples");
    (samples, tracker.reading())
}

#[test]
fn reading_settles_on_a_still_backdrop_and_stops_drawing() {
    // The tracker smooths by 0.22 and the renderer ignores steps of 0.005 or less.
    let tolerance = 0.005 / 0.22;
    for (from, to) in [(0, 255), (255, 0), (0, 143), (255, 112), (128, 128)] {
        let (samples, reading) = read_until_still(from, to, LookParams::default(), 0.0, 18);
        let target = f32::from(to) / 255.0;
        assert!(samples <= 17, "{from}->{to}: {samples}");
        assert!((reading.luma - target).abs() <= tolerance, "{from}->{to}");
    }
    let (_, white) = read_until_still(0, 255, LookParams::default(), 0.0, 18);
    assert!(white.prefers_light_ui);
}

#[test]
fn vibrant_reading_also_comes_to_rest() {
    let black_tint = LookParams {
        tint_color: Some([0.0; 3]),
        ..LookParams::default()
    };
    for look in [LookParams::default(), black_tint] {
        for (from, to) in [(0, 255), (255, 0)] {
            for vibrancy in [0.01, 0.5, 1.0] {
                let (samples, _) = read_until_still(from, to, look, vibrancy, 500);
                println!("vibrancy {vibrancy} {from}->{to}: {samples} samples");
            }
        }
    }
}
