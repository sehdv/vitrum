#![allow(warnings, clippy::all)]
//! Windows whose first attach fails because another renderer holds them, through the public API:
//! what their status says while they come and go, what they look like once they are free, and
//! what is left behind.

use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread::sleep;
use std::time::{Duration, Instant};

use vitrum::{
    BackdropArea, BackdropImage, GlassEffects, GlassEngine, GlassOptions, GlassPreset,
    GlassRenderer, Hwnd, LensSpec, LiquidParams, LookParams, PowerPolicy, WindowStatus,
    inspect_window_visibility,
};
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC,
    DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, GetDIBits, ReleaseDC, SRCCOPY, SelectObject,
};
use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessHandleCount};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, DispatchMessageW, HWND_TOPMOST, MSG, PM_REMOVE, PeekMessageW,
    SW_HIDE, SW_SHOWMINNOACTIVE, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    SetWindowPos, ShowWindow, WINDOW_EX_STYLE, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};
use windows_core::w;

const LIMIT: Duration = Duration::from_secs(60);
/// A turn of the engine takes some 30 ms and an attempt some 100 ms; the longest delay
/// between two attempts is 3 s.
const SOON: Duration = Duration::from_millis(1500);
const PAST_A_RETRY: Duration = Duration::from_millis(3500);
const W: i32 = 120;
const H: i32 = 80;

fn one_at_a_time() -> MutexGuard<'static, ()> {
    static TURN: Mutex<()> = Mutex::new(());
    TURN.lock().unwrap_or_else(PoisonError::into_inner)
}

struct Window(HWND);

impl Window {
    fn open(place: i32, extra: WINDOW_EX_STYLE) -> Self {
        // SAFETY: the system `STATIC` class needs no registration.
        let window = unsafe {
            CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | extra,
                w!("STATIC"),
                w!("vitrum-falsifier-pr33"),
                WS_POPUP,
                40 + 140 * place,
                430,
                W,
                H,
                None,
                None,
                None,
                None,
            )
        };
        Self(window.expect("create the test window"))
    }

    fn glass(place: i32) -> Self {
        Self::open(place, WS_EX_NOREDIRECTIONBITMAP)
    }

    fn id(&self) -> Hwnd {
        Hwnd::new(self.0.0 as isize).expect("non-null window")
    }

    fn show(&self) {
        let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
        // SAFETY: the test's own window.
        unsafe {
            let _ = ShowWindow(self.0, SW_SHOWNOACTIVATE);
            SetWindowPos(self.0, Some(HWND_TOPMOST), 0, 0, 0, 0, flags).expect("raise");
        }
    }

    fn hide(&self) {
        // SAFETY: the test's own window.
        let _ = unsafe { ShowWindow(self.0, SW_HIDE) };
    }

    fn minimise(&self) {
        // SAFETY: the test's own window.
        let _ = unsafe { ShowWindow(self.0, SW_SHOWMINNOACTIVE) };
    }

    fn place(&self, x: i32) {
        // SAFETY: the test's own window.
        unsafe { SetWindowPos(self.0, Some(HWND_TOPMOST), x, 430, W, H, SWP_NOACTIVATE) }
            .expect("move");
    }

    fn seen(&self) -> bool {
        inspect_window_visibility(self.id()).is_rendered()
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        // SAFETY: the test's own window.
        let _ = unsafe { DestroyWindow(self.0) };
    }
}

fn pump() {
    let mut msg = MSG::default();
    // SAFETY: messages of this thread only.
    while unsafe { PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE) }.as_bool() {
        unsafe { DispatchMessageW(&msg) };
    }
}

fn wait_for(what: &str, mut done: impl FnMut() -> bool) {
    let start = Instant::now();
    while !done() {
        assert!(start.elapsed() < LIMIT, "{what}: not within {LIMIT:?}");
        pump();
        sleep(Duration::from_millis(2));
    }
}

fn paused(engine: &GlassEngine, id: Hwnd) -> bool {
    matches!(engine.status(id), Some(WindowStatus::Paused(_)))
}

fn is(engine: &GlassEngine, id: Hwnd, status: WindowStatus) -> bool {
    engine.status(id) == Some(status)
}

fn picture(seed: u8) -> BackdropImage {
    let rgba: Vec<u8> = (0..W * H)
        .flat_map(|i| {
            let (x, y) = ((i % W) as u8, (i / W) as u8);
            [
                seed.wrapping_add(x),
                y.wrapping_mul(3),
                if (x / 12 + y / 12) % 2 == 0 { 220 } else { 30 },
                255,
            ]
        })
        .collect();
    BackdropImage::from_rgba(W as u32, H as u32, &rgba).expect("picture")
}

fn blocker(window: &Window) -> GlassRenderer {
    GlassRenderer::attach_image(
        window.id(),
        &picture(0),
        BackdropArea::Window,
        GlassOptions::default(),
    )
    .expect("hold the window")
}

fn attach(engine: &GlassEngine, window: &Window, over_picture: bool, seed: u8) {
    if over_picture {
        engine.attach_image(
            window.id(),
            picture(seed),
            BackdropArea::Window,
            GlassOptions::default(),
        );
    } else {
        engine.attach(window.id(), GlassOptions::default());
    }
}

/// Every command sent before is done.
fn settle(engine: &GlassEngine) {
    let marker = Window::glass(0);
    engine.attach(marker.id(), GlassOptions::default());
    wait_for("the marker comes", || engine.status(marker.id()).is_some());
    engine.detach(marker.id());
    wait_for("the marker goes", || engine.status(marker.id()).is_none());
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Way {
    Hidden,
    Minimised,
    Covered,
}

/// Takes the window out of sight and back eight times. Each time it must read as paused while
/// out of sight, and soon after it is back as what it is: without glass.
fn comes_and_goes(way: Way, over_picture: bool, attached_hidden: bool) -> Vec<String> {
    let case = format!("{way:?}, picture {over_picture}, attached hidden {attached_hidden}");
    let window = Window::glass(1);
    let neighbour = Window::glass(2);
    let cover = Window::open(1, WINDOW_EX_STYLE(0));
    let held = blocker(&window);
    let engine = GlassEngine::start(PowerPolicy::default());
    let id = window.id();
    neighbour.show();
    engine.attach_image(
        neighbour.id(),
        picture(9),
        BackdropArea::Window,
        GlassOptions::default(),
    );
    if !attached_hidden {
        window.show();
    }
    attach(&engine, &window, over_picture, 5);
    if attached_hidden {
        wait_for(&format!("{case}: paused"), || paused(&engine, id));
        window.show();
    }
    wait_for(&format!("{case}: no glass"), || {
        window.show();
        is(&engine, id, WindowStatus::Fallback)
    });
    wait_for(&format!("{case}: the neighbour"), || {
        neighbour.show();
        is(&engine, neighbour.id(), WindowStatus::Running)
    });

    let mut wrong = Vec::new();
    for round in 0..8 {
        match way {
            Way::Hidden => window.hide(),
            Way::Minimised => window.minimise(),
            Way::Covered => cover.show(),
        }
        wait_for(&format!("{case}, round {round}: paused"), || {
            paused(&engine, id)
        });
        cover.hide();
        window.show();
        let mut since = Instant::now();
        let mut longest = Duration::ZERO;
        wait_for(&format!("{case}, round {round}: no glass again"), || {
            if !window.seen() {
                // Another program covers it just now.
                window.show();
                since = Instant::now();
            }
            let status = engine.status(id);
            let left = !matches!(status, Some(WindowStatus::Paused(_)));
            if left {
                assert_eq!(
                    status,
                    Some(WindowStatus::Fallback),
                    "{case}, round {round}"
                );
            }
            longest = longest.max(since.elapsed());
            left
        });
        if longest > SOON {
            wrong.push(format!(
                "{case}, round {round}: paused for {longest:?} in plain sight"
            ));
        }
        wait_for(&format!("{case}, round {round}: the neighbour"), || {
            // Another program may cover it just now.
            neighbour.show();
            is(&engine, neighbour.id(), WindowStatus::Running)
        });
    }

    // Long out of sight it stays paused, and freed meanwhile it has glass when it is back.
    window.hide();
    wait_for(&format!("{case}: paused"), || paused(&engine, id));
    drop(held);
    let start = Instant::now();
    while start.elapsed() < PAST_A_RETRY {
        assert!(paused(&engine, id), "{case}: {:?}", engine.status(id));
        sleep(Duration::from_millis(5));
    }
    window.show();
    wait_for(&format!("{case}: glass"), || {
        window.show();
        is(&engine, id, WindowStatus::Running)
    });
    wrong
}

/// The delay reaches 3 s at the sixth attempt; for so long the window said it was hidden.
#[test]
fn a_waiting_window_shown_again_does_not_read_as_hidden() {
    let _turn = one_at_a_time();
    let wrong = comes_and_goes(Way::Hidden, true, false);
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_waiting_window_back_in_sight_reads_fallback_whatever_hid_it() {
    let _turn = one_at_a_time();
    let mut wrong = Vec::new();
    let mut ran = 0;
    for (way, over_picture, attached_hidden) in [
        (Way::Covered, true, false),
        (Way::Minimised, true, true),
        (Way::Hidden, false, true),
        (Way::Covered, false, false),
    ] {
        wrong.extend(comes_and_goes(way, over_picture, attached_hidden));
        ran += 1;
    }
    assert_eq!(ran, 4);
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Glass lost for good reads as recovering, also after the window was out of sight. Off every
/// screen the renderer fails, and another one takes the window before the engine has it back.
#[test]
fn keeps_a_window_that_lost_its_glass_recovering() {
    let _turn = one_at_a_time();
    let window = Window::glass(1);
    let id = window.id();
    window.show();
    let engine = GlassEngine::start(PowerPolicy::default());
    engine.attach(id, GlassOptions::default());
    wait_for("glass", || {
        window.show();
        is(&engine, id, WindowStatus::Running)
    });
    window.place(-30_000);
    let mut held = None;
    wait_for("another renderer takes the window", || {
        held = GlassRenderer::attach_image(
            id,
            &picture(0),
            BackdropArea::Window,
            GlassOptions::default(),
        )
        .ok();
        held.is_some()
    });
    window.place(40 + 140);
    for round in 0..5 {
        window.hide();
        wait_for("paused", || paused(&engine, id));
        window.show();
        wait_for("back in sight", || {
            window.show();
            !paused(&engine, id)
        });
        let status = engine.status(id);
        assert_eq!(status, Some(WindowStatus::Recovering), "round {round}");
    }
    drop(held);
    wait_for("glass again", || {
        window.show();
        is(&engine, id, WindowStatus::Running)
    });
}

/// The middle of the window as it is on the screen, BGRA.
fn on_screen(place: i32) -> Vec<u8> {
    let (w, h) = (W - 20, H - 20);
    let mut pixels = vec![0_u8; (w * h * 4) as usize];
    // SAFETY: every object is made, used and freed here; the buffer holds w * h BGRA pixels.
    unsafe {
        let screen = GetDC(None);
        let memory = CreateCompatibleDC(Some(screen));
        let bitmap = CreateCompatibleBitmap(screen, w, h);
        let old = SelectObject(memory, bitmap.into());
        let (x, y) = (50 + 140 * place, 440);
        BitBlt(memory, 0, 0, w, h, Some(screen), x, y, SRCCOPY).expect("copy the screen");
        SelectObject(memory, old);
        let mut info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let lines = GetDIBits(
            memory,
            bitmap,
            0,
            h as u32,
            Some(pixels.as_mut_ptr().cast()),
            &mut info,
            DIB_RGB_COLORS,
        );
        assert_eq!(lines, h, "read the copy");
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(memory);
        ReleaseDC(None, screen);
    }
    pixels
}

fn differing(a: &[u8], b: &[u8]) -> usize {
    a.chunks(4)
        .zip(b.chunks(4))
        .filter(|(a, b)| (0..3).any(|i| a[i].abs_diff(b[i]) > 6))
        .count()
}

fn rest(engine: &GlassEngine, windows: &[&Window]) {
    let start = Instant::now();
    loop {
        for window in windows {
            window.show();
        }
        let before = engine.metrics().frames_rendered;
        sleep(Duration::from_millis(700));
        pump();
        if before > 0 && engine.metrics().frames_rendered == before {
            return;
        }
        assert!(start.elapsed() < LIMIT, "never at rest");
    }
}

/// One window attached at once and one that had to wait, with the same commands.
#[test]
fn keeps_a_window_that_waited_the_same_as_one_that_did_not() {
    let _turn = one_at_a_time();
    let still = GlassEffects {
        speed: 0.0,
        ..GlassEffects::PEARL
    };
    let liquid = LiquidParams {
        merge_px: 30.0,
        lens_corner_power: 4.0,
        corner_radii: Some([30.0, 4.0, 18.0, 0.0]),
        ..LiquidParams::default()
    };
    for global in [false, true] {
        let engine = GlassEngine::start(PowerPolicy::default());
        engine.set_follow_system_prefs(false);
        let windows = [1, 2, 3].map(Window::glass);
        let [at_once, waits, plain] = &windows;
        let held = blocker(waits);
        for window in &windows {
            window.show();
        }
        for window in &windows {
            attach(&engine, window, true, 40);
        }
        wait_for("no glass", || {
            waits.show();
            is(&engine, waits.id(), WindowStatus::Fallback)
        });
        // Another picture in the meantime.
        for window in &windows {
            attach(&engine, window, true, 90);
        }
        let look = LookParams {
            grain: 0.0,
            tint: 0.5,
            ..LookParams::from_preset(GlassPreset::Frosted)
        };
        for window in [at_once, waits] {
            let id = window.id();
            engine.set_window_options(
                id,
                GlassOptions {
                    look,
                    ..GlassOptions::default()
                },
            );
            engine.set_lens(id, 0, Some(LensSpec::capsule(20.0, 20.0, 40.0, 30.0)));
            engine.set_lens(
                id,
                3,
                Some(LensSpec::capsule(62.0, 20.0, 40.0, 30.0).with_tint(0.9, 0.1, 0.1, 0.8)),
            );
            engine.set_lens_snapped(id, 7, Some(LensSpec::capsule(0.0, 0.0, 90.0, 60.0)));
            engine.set_lens_snapped(id, 7, None);
            engine.set_liquid(id, liquid);
            engine.set_effects(id, still);
        }
        if global {
            engine.set_vibrancy(0.8);
            engine.transition_look(LookParams { tint: 0.2, ..look });
        }
        settle(&engine);
        drop(held);
        for window in &windows {
            wait_for("glass", || {
                is(&engine, window.id(), WindowStatus::Running) || {
                    window.show();
                    false
                }
            });
        }
        // A window of another program may lie over one of them for a moment; a real
        // difference stays.
        let start = Instant::now();
        loop {
            rest(&engine, &[at_once, waits, plain]);
            let (a, b, c) = (on_screen(1), on_screen(2), on_screen(3));
            let (same, other) = (differing(&a, &b), differing(&a, &c));
            if same < 60 && other > 300 {
                break;
            }
            let seen = [at_once, waits, plain].map(|w| w.seen());
            println!("global {global}: {same} differ, {other} from a plain one, seen {seen:?}");
            assert!(
                start.elapsed() < LIMIT,
                "global {global}: {same} pixels differ, {other} from a window without the \
                 commands; readings {:?} and {:?}",
                engine.backdrop_reading(at_once.id()),
                engine.backdrop_reading(waits.id())
            );
        }
    }
}

/// Detached, destroyed or its engine freed while it waits: nothing takes the window again.
#[test]
fn keeps_a_window_that_was_given_up_free() {
    let _turn = one_at_a_time();
    for over_picture in [true, false] {
        let engine = GlassEngine::start(PowerPolicy::default());
        let other_engine = GlassEngine::start(PowerPolicy::default());
        let windows = [1, 2, 3, 4].map(Window::glass);
        for window in &windows {
            window.show();
        }
        let mut held: Vec<_> = windows.iter().map(blocker).collect();
        let [detached, twice, freed, hidden] = &windows;
        for window in [detached, twice, hidden] {
            attach(&engine, window, over_picture, 1);
        }
        attach(&other_engine, freed, over_picture, 1);
        for (engine, window) in [
            (&engine, detached),
            (&engine, twice),
            (&engine, hidden),
            (&other_engine, freed),
        ] {
            wait_for("no glass", || {
                window.show();
                is(engine, window.id(), WindowStatus::Fallback)
            });
        }
        hidden.hide();
        wait_for("paused", || paused(&engine, hidden.id()));
        engine.detach(detached.id());
        engine.detach(hidden.id());
        attach(&engine, twice, over_picture, 2);
        engine.detach(twice.id());
        engine.set_lens(twice.id(), 0, Some(LensSpec::capsule(1.0, 1.0, 30.0, 20.0)));
        engine.set_look(LookParams::from_preset(GlassPreset::Frosted));
        drop(other_engine);
        settle(&engine);
        hidden.show();
        held.clear();
        let start = Instant::now();
        while start.elapsed() < PAST_A_RETRY {
            for window in [detached, twice, hidden] {
                assert_eq!(engine.status(window.id()), None);
            }
            pump();
            sleep(Duration::from_millis(5));
        }
        assert_eq!(engine.metrics().active_windows, 0);
        for window in &windows {
            drop(blocker(window));
        }
    }
}

fn handles() -> i64 {
    let mut count = 0;
    // SAFETY: the pseudo handle of this process and a live `u32`.
    unsafe { GetProcessHandleCount(GetCurrentProcess(), &mut count) }.expect("count");
    i64::from(count)
}

const CHILD: &str = "VITRUM_FALSIFIER_PR33_CHILD";

/// Each new attach of a held window is one failed attempt at once. Counted in a process of its
/// own. What is lost at every attempt grows in every block; what Windows and the driver make or
/// free now and then does not.
#[test]
fn keeps_no_handle_of_failed_attempts() {
    let _turn = one_at_a_time();
    if std::env::var_os(CHILD).is_some() {
        count_failed_attempts();
        println!("counted to the end");
    } else {
        let output = std::process::Command::new(std::env::current_exe().expect("this test"))
            .args([
                "keeps_no_handle_of_failed_attempts",
                "--exact",
                "--nocapture",
            ])
            .env(CHILD, "1")
            .output()
            .expect("run the child");
        let text = String::from_utf8_lossy(&output.stdout);
        let errors = String::from_utf8_lossy(&output.stderr);
        println!("{text}\n{errors}");
        assert!(output.status.success(), "{}", output.status);
        assert!(text.contains("counted to the end"), "nothing was counted");
    }
}

fn count_failed_attempts() {
    const BLOCKS: usize = 5;
    const ATTEMPTS: i64 = 50;
    let engine = GlassEngine::start(PowerPolicy::default());
    let window = Window::glass(1);
    window.show();
    let _held = blocker(&window);
    for over_picture in [true, false] {
        let mut counts = Vec::new();
        for _ in 0..=BLOCKS {
            for attempt in 0..ATTEMPTS {
                attach(&engine, &window, over_picture, 1);
                if attempt % 10 == 9 {
                    // Out of sight nothing would be tried.
                    wait_for("no glass", || {
                        window.show();
                        is(&engine, window.id(), WindowStatus::Fallback)
                    });
                }
            }
            settle(&engine);
            counts.push(handles());
        }
        let grown: Vec<i64> = counts.windows(2).map(|two| two[1] - two[0]).collect();
        println!("picture {over_picture}: {grown:?} handles per {ATTEMPTS} attempts");
        assert_eq!(grown.len(), BLOCKS);
        assert!(
            grown.iter().any(|&more| more < ATTEMPTS / 2),
            "picture {over_picture}: {grown:?} handles per {ATTEMPTS} attempts"
        );
    }
}
