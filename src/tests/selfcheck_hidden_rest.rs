//! The worker's pace counts the movement of drawn windows only.

use super::tests::{TestWindow, handle, renderer_with, settle, wait_until};
use super::*;
use crate::visibility::WindowVisibility;

const FAST: Duration = Duration::from_millis(8);
const PATIENT: Duration = Duration::from_secs(60);
const MOVES: [Move; 4] = [Move::None, Move::Presence, Move::Lens, Move::Fade];
const POWERS: [PowerSource; 3] = [PowerSource::Ac, PowerSource::Battery, PowerSource::Unknown];
const UNDRAWN: [WindowStatus; 2] = [
    WindowStatus::Paused(WindowVisibility::Hidden),
    WindowStatus::Paused(WindowVisibility::Occluded),
];
const DRAWN: [WindowStatus; 2] = [WindowStatus::Running, WindowStatus::Recovering];

#[derive(Debug, Clone, Copy, PartialEq)]
enum Move {
    None,
    Presence,
    Lens,
    Fade,
}

type Windows = HashMap<Hwnd, ManagedWindow>;

fn lens(x: f32) -> LensSpec {
    LensSpec {
        x,
        y: 40.0,
        width: 60.0,
        height: 40.0,
        corner_radius: 12.0,
        opacity: 1.0,
        refraction_boost: 1.0,
        rim_boost: 1.0,
        tint_rgba: [0.0; 4],
    }
}

fn draw(renderer: &mut GlassRenderer) -> bool {
    renderer
        .render_frame(Some(Duration::from_millis(100)))
        .is_ok_and(|drawn| drawn)
}

/// Adds a window whose renderer has drawn a frame and then got `movement`.
fn add(windows: &mut Windows, window: &TestWindow, movement: Move) -> Hwnd {
    let hwnd = window.hwnd();
    // Attached while hidden, the entry has no renderer of its own yet.
    let shared = Arc::new(RwLock::new(SharedSnapshot::default()));
    let mut transition = LookTransition::new(LookParams::default());
    let attach = EngineCmd::Attach {
        hwnd,
        options: GlassOptions::default(),
    };
    handle(
        attach,
        windows,
        &mut None,
        &mut transition,
        &mut 0.0,
        &shared,
    );
    window.show();
    let mut lenses = [None; MAX_LENSES];
    lenses[0] = Some(lens(20.0));
    let mut renderer = renderer_with(hwnd, GlassOptions::default(), &lenses).expect("attach");
    assert!(
        wait_until(PATIENT, || draw(&mut renderer)),
        "no first frame"
    );
    match movement {
        Move::None => {}
        Move::Presence => renderer.set_liquid(LiquidParams {
            presence: 0.0,
            ..Default::default()
        }),
        Move::Lens => renderer.set_lens(0, Some(lens(400.0))),
        Move::Fade => renderer.set_lens(0, None),
    }
    assert_eq!(
        renderer.is_animating(),
        movement != Move::None,
        "{movement:?}"
    );
    windows.get_mut(&hwnd).expect("queued").renderer = Some(renderer);
    hwnd
}

fn sleep_of(windows: &Windows, transitioning: bool, power: PowerSource) -> Duration {
    compute_worker_sleep(windows, transitioning, PowerPolicy::default(), power)
}

/// The sleep of a worker whose windows all stand still.
fn rest(power: PowerSource) -> Duration {
    let interval = PowerPolicy::default()
        .frame_interval(WindowVisibility::VisibleForeground, power, false)
        .expect("a visible window has a pace");
    interval.min(Duration::from_millis(33))
}

#[test]
fn only_a_drawn_window_keeps_the_worker_fast() {
    for movement in MOVES {
        let window = TestWindow::hidden();
        let mut windows = Windows::new();
        let hwnd = add(&mut windows, &window, movement);
        for status in UNDRAWN.into_iter().chain(DRAWN) {
            windows.get_mut(&hwnd).expect("added").status = status;
            for power in POWERS {
                let fast = movement != Move::None && DRAWN.contains(&status);
                let want = if fast { FAST } else { rest(power) };
                let case = format!("{movement:?} {status:?} {power:?}");
                assert_eq!(sleep_of(&windows, false, power), want, "{case}");
                assert_eq!(sleep_of(&windows, true, power), FAST, "transition, {case}");
            }
            let entry = &windows[&hwnd];
            assert_eq!(entry.status, status);
            let renderer = entry.renderer.as_ref().expect("kept");
            assert_eq!(renderer.is_animating(), movement != Move::None);
        }
        // Shown again: the movement is still there and drawing ends it.
        let entry = windows.get_mut(&hwnd).expect("added");
        entry.status = WindowStatus::Running;
        let renderer = entry.renderer.as_mut().expect("kept");
        let ended = wait_until(PATIENT, || {
            draw(renderer);
            !renderer.is_animating()
        });
        assert!(ended, "{movement:?} never ends");
        assert_eq!(
            sleep_of(&windows, false, PowerSource::Ac),
            rest(PowerSource::Ac)
        );
    }
    assert_eq!(
        sleep_of(&Windows::new(), true, PowerSource::Ac),
        Duration::from_millis(50)
    );
}

/// Every status of every window against every status of the others: only a mover
/// that is not paused makes the worker fast, whatever the power policy.
#[test]
fn any_mix_of_windows_is_fast_only_for_a_drawn_mover() {
    let statuses: Vec<WindowStatus> = [
        WindowVisibility::Destroyed,
        WindowVisibility::Hidden,
        WindowVisibility::Occluded,
        WindowVisibility::VisibleBackground,
        WindowVisibility::VisibleForeground,
    ]
    .into_iter()
    .map(WindowStatus::Paused)
    .chain(DRAWN)
    .collect();
    let screen = [(); 4].map(|()| TestWindow::hidden());
    let mut windows = Windows::new();
    let movers: Vec<(Hwnd, Move)> = screen
        .iter()
        .zip(MOVES)
        .map(|(window, movement)| (add(&mut windows, window, movement), movement))
        .collect();
    // A window without a renderer, which has nothing to move.
    let bare = TestWindow::hidden();
    let attach = EngineCmd::Attach {
        hwnd: bare.hwnd(),
        options: GlassOptions::default(),
    };
    let shared = Arc::new(RwLock::new(SharedSnapshot::default()));
    let mut transition = LookTransition::new(LookParams::default());
    handle(
        attach,
        &mut windows,
        &mut None,
        &mut transition,
        &mut 0.0,
        &shared,
    );
    assert!(windows[&bare.hwnd()].renderer.is_none());

    let mut cases = 0;
    for mix in 0..statuses.len().pow(5) {
        let mut rest_of_mix = mix;
        let mut fast = false;
        for &(hwnd, movement) in movers.iter().chain([&(bare.hwnd(), Move::None)]) {
            let status = statuses[rest_of_mix % statuses.len()];
            rest_of_mix /= statuses.len();
            windows.get_mut(&hwnd).expect("added").status = status;
            fast |= movement != Move::None && !matches!(status, WindowStatus::Paused(_));
        }
        let want = if fast { FAST } else { rest(PowerSource::Ac) };
        let got = sleep_of(&windows, false, PowerSource::Ac);
        assert_eq!(got, want, "mix {mix}");
        cases += 1;
    }
    assert_eq!(cases, 16_807);

    for window in windows.values_mut() {
        window.status = WindowStatus::Paused(WindowVisibility::Hidden);
    }
    for fps in [1, 30, 60, 240] {
        let policy = PowerPolicy {
            foreground_ac_fps: fps,
            ..PowerPolicy::default()
        };
        let want = Duration::from_micros(1_000_000 / u64::from(fps)).min(Duration::from_millis(33));
        let got = compute_worker_sleep(&windows, false, policy, PowerSource::Ac);
        assert_eq!(got, want, "all hidden at {fps} fps");
    }
}

/// Median time in which the worker passes over one concealed window ten times.
fn ten_turns(engine: &GlassEngine) -> Duration {
    let mut times: Vec<Duration> = (0..9)
        .map(|_| {
            let (start, from) = (Instant::now(), engine.metrics().frames_skipped);
            assert!(
                wait_until(PATIENT, || engine.metrics().frames_skipped >= from + 10),
                "the worker stands still"
            );
            start.elapsed()
        })
        .collect();
    times.sort();
    times[4]
}

#[test]
fn a_hidden_or_minimised_window_lets_the_worker_rest() {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{SW_HIDE, SW_SHOWMINNOACTIVE, ShowWindow};

    for conceal in [SW_HIDE, SW_SHOWMINNOACTIVE] {
        let window = TestWindow::hidden();
        window.show();
        let hwnd = window.hwnd();
        let engine = GlassEngine::start(PowerPolicy::default());
        let rendered = || engine.metrics().frames_rendered;
        engine.attach(hwnd, GlassOptions::default());
        assert!(wait_until(PATIENT, || rendered() > 0), "no first frame");
        let paused = || matches!(engine.status(hwnd), Some(WindowStatus::Paused(_)));
        let hide = || {
            // SAFETY: Our own live window, on its own thread.
            let _ = unsafe { ShowWindow(HWND(hwnd.0 as *mut _), conceal) };
            assert!(wait_until(PATIENT, paused), "{conceal:?}: not paused");
        };
        let show = || {
            let drawn = rendered();
            window.show();
            assert!(
                wait_until(PATIENT, || rendered() > drawn),
                "{conceal:?}: no frame after showing"
            );
        };
        hide();
        // The fastest of three: a stall of the machine here would make every later turn look short.
        let before = (0..3).map(|_| ten_turns(&engine)).min().expect("three");
        let rests = |what: &str| {
            settle(&engine);
            let after = ten_turns(&engine);
            assert!(
                after * 10 >= before * 7,
                "{conceal:?}, {what}: ten turns took {before:?} at rest and take {after:?}"
            );
            assert!(paused(), "{conceal:?}, {what}");
        };
        for (what, spec) in [
            ("new lens", Some(lens(20.0))),
            ("moved lens", Some(lens(400.0))),
            ("faded lens", None),
        ] {
            engine.set_lens(hwnd, 0, spec);
            rests(what);
        }
        show();
        // Concealed while the movement is under way.
        engine.set_lens(hwnd, 1, Some(lens(20.0)));
        engine.set_liquid(
            hwnd,
            LiquidParams {
                presence: 0.0,
                ..Default::default()
            },
        );
        hide();
        rests("hidden mid-movement");
        show();
    }
}
