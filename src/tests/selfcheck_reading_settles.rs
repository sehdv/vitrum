//! The reading of a window at rest ends at what is behind it, and then all is quiet.

use std::thread::sleep;

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOSIZE, SetWindowPos,
    WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
    WS_VISIBLE,
};
use windows_core::w;

use super::tests::{TestWindow, handle};
use super::*;
use crate::ScreenRect;

const X: i32 = 20;
const Y: i32 = 560;

struct Shown(HWND);

impl Shown {
    fn new() -> Self {
        // SAFETY: a system window class needs no registration; valid parameters.
        let win = unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST,
                w!("STATIC"),
                w!("vitrum-reading-settles"),
                WS_POPUP | WS_VISIBLE,
                X,
                Y,
                120,
                80,
                None,
                None,
                None,
                None,
            )
        };
        Self(win.expect("window"))
    }

    /// Moves the window to `x` and keeps it over other programs.
    fn place(&self, x: i32) {
        let flags = SWP_NOSIZE | SWP_NOACTIVATE;
        // SAFETY: our own live window.
        unsafe { SetWindowPos(self.0, Some(HWND_TOPMOST), x, Y, 0, 0, flags) }.expect("place");
    }
}

impl Drop for Shown {
    fn drop(&mut self) {
        // SAFETY: owned test window.
        let _ = unsafe { DestroyWindow(self.0) };
    }
}

fn within(mut done: impl FnMut() -> bool) -> bool {
    let until = Instant::now() + Duration::from_secs(8);
    while !done() {
        if Instant::now() > until {
            return false;
        }
        sleep(Duration::from_millis(20));
    }
    true
}

/// No frame drawn and no change of the reading for half a second.
fn rests(engine: &GlassEngine, hwnd: Hwnd) -> bool {
    within(|| {
        let now = || {
            (
                engine.metrics().frames_rendered,
                engine.backdrop_reading(hwnd),
            )
        };
        let before = now();
        sleep(Duration::from_millis(500));
        now() == before
    })
}

#[test]
fn a_moved_window_reads_its_new_place_and_comes_to_rest() {
    // BGR, and the red and green here are equally bright.
    let pairs = [([0u8; 3], [255u8; 3]), ([0, 0, 255], [0, 76, 0])];
    for vibrancy in [0.0, 1.0] {
        for frost in [0.0, 0.5] {
            for (left, right) in pairs {
                let case = format!("vibrancy {vibrancy}, frost {frost}, {left:?} to {right:?}");
                let engine = GlassEngine::start(PowerPolicy::default());
                engine.set_vibrancy(vibrancy);
                let win = Shown::new();
                win.place(X);
                let hwnd = Hwnd::new(win.0.0 as isize).expect("hwnd");
                let bgra: Vec<u8> = (0..480 * 80)
                    .flat_map(|i| {
                        let [b, g, r] = if i % 480 < 240 { left } else { right };
                        [b, g, r, 255]
                    })
                    .collect();
                let picture = BackdropImage::from_bgra(480, 80, &bgra).expect("picture");
                let mut options = GlassOptions::default();
                options.look.frost = frost;
                let area = BackdropArea::Screen(ScreenRect::from_xywh(X, Y, 480, 80));
                engine.attach_image(hwnd, picture, area, options);
                let reads = |bgr: [u8; 3]| {
                    let got = engine.backdrop_reading(hwnd).dominant_rgb;
                    (0..3).all(|i| (got[i] - f32::from(bgr[2 - i]) / 255.0).abs() < 0.05)
                };
                assert!(within(|| reads(left)), "{case}: before");
                assert!(rests(&engine, hwnd), "{case}: at rest before");
                win.place(X + 300);
                assert!(
                    within(|| reads(right)),
                    "{case}: {:?}",
                    engine.backdrop_reading(hwnd)
                );
                assert!(rests(&engine, hwnd), "{case}: at rest after");
                assert!(reads(right), "{case}: stays");
            }
        }
    }
}

/// A window of the worker's, held by hand: hidden, so without a renderer.
fn held() -> (TestWindow, ManagedWindow) {
    let test = TestWindow::hidden();
    let mut windows = HashMap::new();
    let cmd = EngineCmd::Attach {
        hwnd: test.hwnd(),
        options: GlassOptions::default(),
    };
    assert!(handle(
        cmd,
        &mut windows,
        &mut None,
        &mut LookTransition::new(LookParams::default()),
        &mut 0.0,
        &Arc::default(),
    ));
    let win = windows.remove(&test.hwnd()).expect("window");
    (test, win)
}

#[test]
fn samples_settle_and_hand_on_only_what_changed() {
    let looks = super::tests::settings();
    let (_test, mut win) = held();
    for bgra in [
        [255u8; 4],
        [0, 0, 0, 255],
        [0, 0, 255, 255],
        [0, 76, 0, 255],
    ] {
        win.settled = false;
        let mut taken = 0;
        while !win.settled {
            ingest_sample(&mut win, &looks, Some(&bgra));
            taken += 1;
            assert!(taken < 60, "{bgra:?}: never settles");
        }
        let want = f32::from(bgra[2]) / 255.0;
        assert!(
            (win.tracker.reading().dominant_rgb[0] - want).abs() < 0.01,
            "{bgra:?}"
        );
        win.sent.clear();
        ingest_sample(&mut win, &looks, Some(&bgra));
        assert!(
            win.sent.is_empty() && win.settled,
            "{bgra:?}: handed on again"
        );
    }
    // A reading that cannot be taken ends the sampling too.
    for sample in [None, Some(&[][..])] {
        win.settled = false;
        ingest_sample(&mut win, &looks, sample);
        assert!(win.settled && win.sent.is_empty(), "{sample:?}");
    }
}

#[test]
fn a_rebuilt_renderer_gets_the_kept_reading() {
    let looks = Looks {
        vibrancy: 1.0,
        ..super::tests::settings()
    };
    let (_test, mut win) = held();
    hand_on_reading(&mut win, &looks);
    assert!(win.sent.is_empty(), "never sampled");
    for bgra in [[255u8; 4], [0, 0, 255, 255]] {
        ingest_sample(&mut win, &looks, Some(&bgra));
        win.sent.clear();
        hand_on_reading(&mut win, &looks);
        let want = looks.adapt(win.options.look, win.tracker.reading());
        assert_eq!(win.sent, [want], "{bgra:?}");
    }
}

#[test]
fn idle_samples_wait_for_quiet_over_the_screen_only() {
    let looks = super::tests::settings();
    let (_test, mut win) = held();
    // A renderer is all that is missing, and a hidden window has none.
    for settled in [false, true] {
        win.settled = settled;
        win.status = WindowStatus::Running;
        assert!(!win.awaits_sample(&looks), "no renderer");
    }
    let picture = (BackdropImage::solid([9, 9, 9]), BackdropArea::Window);
    let test = TestWindow::hidden();
    test.show();
    win.renderer = Some(
        GlassRenderer::attach_image(test.hwnd(), &picture.0, picture.1, GlassOptions::default())
            .expect("renderer"),
    );
    let hidden = WindowStatus::Paused(crate::visibility::WindowVisibility::Hidden);
    let (now, long_ago) = (Duration::ZERO, Duration::from_secs(1));
    for (settled, status, still, drawn, due) in [
        (false, WindowStatus::Running, true, now, true),
        (false, WindowStatus::Running, false, now, false),
        (false, WindowStatus::Running, false, long_ago, true),
        (true, WindowStatus::Running, true, long_ago, false),
        (false, hidden, true, long_ago, false),
        (false, WindowStatus::Recovering, true, long_ago, false),
    ] {
        win.settled = settled;
        win.status = status;
        win.source = still.then(|| picture.clone());
        win.last_render = Instant::now() - drawn;
        assert_eq!(
            win.idle_sample_due(&looks),
            due,
            "{settled} {status:?} {still} {drawn:?}"
        );
    }
    // A solid pane never keeps the worker awake; not following the settings, none is solid.
    win.settled = false;
    win.status = WindowStatus::Running;
    win.source = Some(picture.clone());
    let mut solid_ran = 0;
    for (follow, high_contrast, transparency) in [
        (true, true, true),
        (true, false, false),
        (true, true, false),
        (false, true, false),
        (true, false, true),
    ] {
        let mut looks = super::tests::settings();
        looks.follow = follow;
        looks.prefs.high_contrast = high_contrast;
        looks.prefs.transparency_enabled = transparency;
        let glass = !follow || (transparency && !high_contrast);
        let case = format!("{follow} {high_contrast} {transparency}");
        assert_eq!(win.awaits_sample(&looks), glass, "{case}");
        assert_eq!(win.idle_sample_due(&looks), glass, "{case}");
        solid_ran += 1;
    }
    assert_eq!(solid_ran, 5);
}

/// Small steps of brightness around the switch between the tones, and a new
/// picture for the same window.
#[test]
fn close_brightnesses_and_a_new_picture_are_read_exactly_and_rest() {
    const LEVELS: [u8; 6] = [126, 130, 128, 129, 127, 131];
    for frost in [0.0, 0.5] {
        let engine = GlassEngine::start(PowerPolicy::default());
        engine.set_vibrancy(1.0);
        let win = Shown::new();
        win.place(X + 15);
        let hwnd = Hwnd::new(win.0.0 as isize).expect("hwnd");
        let bgra: Vec<u8> = (0..900 * 80)
            .flat_map(|i| {
                let level = LEVELS[i % 900 / 150];
                [level, level, level, 255]
            })
            .collect();
        let picture = BackdropImage::from_bgra(900, 80, &bgra).expect("picture");
        let mut options = GlassOptions::default();
        options.look.frost = frost;
        let area = BackdropArea::Screen(ScreenRect::from_xywh(X, Y, 900, 80));
        engine.attach_image(hwnd, picture, area, options);
        let reads = |level: u8| {
            let got = engine.backdrop_reading(hwnd).luma;
            (got - f32::from(level) / 255.0).abs() < 0.006
        };
        let check = |level: u8, case: &str| {
            assert!(
                within(|| reads(level)),
                "frost {frost}, {case}: {:?}",
                engine.backdrop_reading(hwnd)
            );
            assert!(rests(&engine, hwnd), "frost {frost}, {case}: at rest");
            assert!(reads(level), "frost {frost}, {case}: stays");
        };
        let mut ran = 0;
        for (i, level) in LEVELS.into_iter().enumerate() {
            win.place(X + 15 + 150 * i as i32);
            check(level, &format!("section {i}"));
            ran += 1;
        }
        assert_eq!(ran, 6);
        for level in [0, 255] {
            let picture = BackdropImage::solid([level; 3]);
            engine.attach_image(hwnd, picture, BackdropArea::Window, options);
            check(level, &format!("new picture {level}"));
        }
    }
}
