//! `GlassEngine::attach_image` and `set_fallback_image`, through the public API.

use std::sync::atomic::{AtomicI32, Ordering};
use std::thread::sleep;
use std::time::{Duration, Instant};

use vitrum::{
    BackdropArea, BackdropImage, CaptureMode, GlassEngine, GlassOptions, GlassPreset, Hwnd,
    LensSpec, LiquidParams, LookParams, PowerPolicy, ScreenRect, WindowStatus,
};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, SW_HIDE, SW_SHOWNOACTIVATE, ShowWindow, WS_EX_NOACTIVATE,
    WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};
use windows::core::w;

/// A topmost window of its own place, so that no other test covers it.
struct Window(HWND);

impl Window {
    fn new(visible: bool) -> Self {
        static PLACE: AtomicI32 = AtomicI32::new(0);
        let x = 40 + 130 * PLACE.fetch_add(1, Ordering::Relaxed);
        // SAFETY: the system `STATIC` class needs no registration.
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST,
                w!("STATIC"),
                w!("vitrum-fallback-image"),
                WS_POPUP,
                x,
                40,
                120,
                80,
                None,
                None,
                None,
                None,
            )
        }
        .expect("window");
        let window = Self(hwnd);
        if visible {
            window.show(true);
        }
        window
    }

    fn show(&self, shown: bool) {
        let command = if shown { SW_SHOWNOACTIVATE } else { SW_HIDE };
        // SAFETY: the test's own window.
        let _ = unsafe { ShowWindow(self.0, command) };
    }

    fn hwnd(&self) -> Hwnd {
        Hwnd::new(self.0.0 as isize).expect("hwnd")
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        // SAFETY: the test's own window.
        let _ = unsafe { DestroyWindow(self.0) };
    }
}

fn wait(what: &str, done: impl Fn() -> bool) {
    let until = Instant::now() + Duration::from_secs(5);
    while !done() {
        assert!(Instant::now() < until, "timed out: {what}");
        sleep(Duration::from_millis(10));
    }
}

/// Waits until no frame has been drawn for a while, and gives the count.
fn at_rest(engine: &GlassEngine) -> u64 {
    let until = Instant::now() + Duration::from_secs(10);
    loop {
        let before = engine.metrics().frames_rendered;
        sleep(Duration::from_millis(400));
        if engine.metrics().frames_rendered == before {
            return before;
        }
        assert!(Instant::now() < until, "never at rest");
    }
}

fn draws(engine: &GlassEngine, what: &str, change: impl FnOnce()) {
    let before = at_rest(engine);
    change();
    wait(what, || engine.metrics().frames_rendered > before);
}

fn grey(level: u8, width: u32, height: u32) -> BackdropImage {
    let pixels = [level, level, level, 255].repeat((width * height) as usize);
    BackdropImage::from_bgra(width, height, &pixels).expect("picture")
}

fn sharp() -> GlassOptions {
    GlassOptions {
        look: LookParams {
            frost: 0.0,
            ..LookParams::default()
        },
        ..GlassOptions::default()
    }
}

#[test]
fn a_picture_window_runs_reads_its_brightness_and_takes_every_setting() {
    let engine = GlassEngine::start(PowerPolicy::default());
    let pictures = [
        ("white", grey(255, 1, 1), GlassOptions::default()),
        ("black", grey(0, 1, 1), GlassOptions::default()),
        ("shrunk, no blur", grey(204, 2000, 1200), sharp()),
        (
            "shrunk, blur",
            grey(51, 2000, 1200),
            GlassOptions::default(),
        ),
    ];
    for (case, picture, options) in pictures {
        let win = Window::new(true);
        let hwnd = win.hwnd();
        let luma = f32::from(picture.bgra()[0]) / 255.0;
        engine.attach_image(hwnd, picture, BackdropArea::Window, options);
        wait(case, || {
            (engine.backdrop_reading(hwnd).luma - luma).abs() < 0.03
        });
        assert_eq!(engine.status(hwnd), Some(WindowStatus::Running), "{case}");
        assert_eq!(engine.metrics().capture_mode, Some(CaptureMode::Still));

        draws(&engine, "lens", || {
            let lens = LensSpec::capsule(10.0, 10.0, 40.0, 30.0);
            engine.set_lens(hwnd, 0, Some(lens));
        });
        draws(&engine, "cursor", || {
            engine.set_cursor(hwnd, Some([20.0, 20.0]));
        });
        draws(&engine, "liquid", || {
            let presence = 0.5;
            engine.set_liquid(
                hwnd,
                LiquidParams {
                    presence,
                    ..LiquidParams::default()
                },
            );
        });
        draws(&engine, "look", || {
            let mut changed = options;
            changed.look.rim_light = 0.9;
            engine.set_window_options(hwnd, changed);
        });
        draws(&engine, "hide and show", || {
            win.show(false);
            sleep(Duration::from_millis(200));
            win.show(true);
            engine.set_cursor(hwnd, Some([30.0, 30.0]));
        });
        assert_eq!(engine.metrics().capture_mode, Some(CaptureMode::Still));
        engine.detach(hwnd);
        wait("detach", || engine.status(hwnd).is_none());
    }
}

#[test]
fn a_hidden_window_gets_its_picture_when_shown() {
    let engine = GlassEngine::start(PowerPolicy::default());
    let win = Window::new(false);
    let hwnd = win.hwnd();
    engine.attach_image(hwnd, grey(255, 4, 4), BackdropArea::Window, sharp());
    wait("paused", || {
        matches!(engine.status(hwnd), Some(WindowStatus::Paused(_)))
    });
    win.show(true);
    wait("running", || {
        engine.status(hwnd) == Some(WindowStatus::Running)
    });
    wait("bright", || engine.backdrop_reading(hwnd).luma > 0.9);
    assert_eq!(engine.metrics().capture_mode, Some(CaptureMode::Still));
}

#[test]
fn a_fallback_picture_leaves_working_and_dead_windows_alone() {
    let engine = GlassEngine::start(PowerPolicy::default());
    let win = Window::new(true);
    let hwnd = win.hwnd();
    engine.attach_image(hwnd, grey(255, 4, 4), BackdropArea::Window, sharp());
    wait("bright", || engine.backdrop_reading(hwnd).luma > 0.9);
    let frames = at_rest(&engine);
    engine.set_fallback_image(Some(grey(0, 4, 4)));
    engine.set_fallback_image(None);
    engine.set_fallback_image(Some(grey(0, 4, 4)));
    sleep(Duration::from_millis(300));
    assert_eq!(engine.metrics().frames_rendered, frames);

    let dead = Window::new(false);
    let gone = dead.hwnd();
    drop(dead);
    engine.attach(gone, GlassOptions::default());
    wait("dead window", || {
        engine.status(gone) == Some(WindowStatus::Fallback)
    });
}

fn shows(engine: &GlassEngine, hwnd: Hwnd, rgb: [u8; 3], what: &str) {
    wait(what, || {
        let got = engine.backdrop_reading(hwnd).dominant_rgb;
        (0..3).all(|i| (got[i] - f32::from(rgb[i]) / 255.0).abs() < 0.03)
    });
    assert_eq!(engine.status(hwnd), Some(WindowStatus::Running), "{what}");
}

#[test]
fn a_window_changes_between_screen_and_pictures_in_any_order() {
    let engine = GlassEngine::start(PowerPolicy::default());
    let win = Window::new(true);
    let hwnd = win.hwnd();
    let colours = [[255, 0, 0], [0, 0, 255], [255, 255, 255], [0, 0, 0]];
    let running = || engine.status(hwnd) == Some(WindowStatus::Running);
    for (step, rgb) in colours.iter().cycle().take(12).enumerate() {
        let what = format!("step {step}");
        if step % 3 == 0 {
            engine.attach(hwnd, sharp());
            wait(&what, || {
                running() && engine.metrics().capture_mode != Some(CaptureMode::Still)
            });
        }
        if step % 4 == 3 {
            engine.detach(hwnd);
        }
        // A reading of its own at once: nothing of the old picture is mixed in.
        let picture = BackdropImage::solid(*rgb);
        engine.attach_image(hwnd, picture, BackdropArea::Window, sharp());
        shows(&engine, hwnd, *rgb, &what);
        assert_eq!(engine.metrics().capture_mode, Some(CaptureMode::Still));
    }
}

#[test]
fn several_picture_windows_each_keep_their_own_reading_and_settings() {
    let engine = GlassEngine::start(PowerPolicy::default());
    let colours = [[255, 0, 0], [0, 255, 0], [0, 0, 255]];
    let windows: Vec<Window> = colours.iter().map(|_| Window::new(true)).collect();
    for (win, rgb) in windows.iter().zip(colours) {
        let picture = BackdropImage::solid(rgb);
        engine.attach_image(win.hwnd(), picture, BackdropArea::Window, sharp());
    }
    for (win, rgb) in windows.iter().zip(colours) {
        shows(&engine, win.hwnd(), rgb, "own reading");
    }
    draws(&engine, "vibrancy", || engine.set_vibrancy(1.0));
    draws(&engine, "preset", || {
        engine.set_preset(GlassPreset::Frosted)
    });
    draws(&engine, "transition", || {
        engine.transition_preset(GlassPreset::Liquid);
    });
    for (win, rgb) in windows.iter().zip(colours) {
        shows(&engine, win.hwnd(), rgb, "after the settings");
    }
}

#[test]
fn a_screen_area_gives_the_reading_of_the_part_behind_the_window() {
    let engine = GlassEngine::start(PowerPolicy::default());
    let win = Window::new(true);
    let hwnd = win.hwnd();
    let mut rect = windows::Win32::Foundation::RECT::default();
    // SAFETY: the test's own window; `rect` is a valid out-pointer.
    unsafe { windows::Win32::UI::WindowsAndMessaging::GetWindowRect(win.0, &mut rect) }
        .expect("rect");
    let (x, y) = (rect.left, rect.top);
    let (w, h) = (rect.right - x, rect.bottom - y);
    // Black left of white, wider than the window, so the window covers one half.
    let halves = [[0, 0, 0, 255], [255, 255, 255, 255]].concat();
    let halves = BackdropImage::from_bgra(2, 1, &halves).expect("picture");
    for (left, want) in [(x, [0, 0, 0]), (x - 2 * w, [255, 255, 255])] {
        let area = BackdropArea::Screen(ScreenRect::from_xywh(left, y, 4 * w, h));
        engine.attach_image(hwnd, halves.clone(), area, sharp());
        shows(&engine, hwnd, want, "half");
    }
    // A sample of megabytes: a huge picture squeezed into the window's middle.
    let (cx, cy) = (x + w / 2 - 4, y + h / 2 - 4);
    let area = BackdropArea::Screen(ScreenRect::from_xywh(cx, cy, 8, 8));
    for level in [204, 51] {
        engine.attach_image(hwnd, grey(level, 1024, 1024), area, sharp());
        shows(&engine, hwnd, [level; 3], "huge sample");
    }
}

#[test]
fn a_window_that_cannot_be_drawn_leaves_the_engine_working() {
    let engine = GlassEngine::start(PowerPolicy::default());
    engine.set_fallback_image(Some(grey(0, 4, 4)));
    let never = Hwnd::new(0x7FFF_0001).expect("non-zero");
    engine.attach_image(never, grey(255, 1, 1), BackdropArea::Window, sharp());
    wait("no such window", || {
        engine.status(never) == Some(WindowStatus::Fallback)
    });

    let (bad, good) = (Window::new(true), Window::new(true));
    let empty = BackdropArea::Screen(ScreenRect::from_xywh(0, 0, 0, 0));
    engine.attach_image(bad.hwnd(), grey(255, 1, 1), empty, sharp());
    engine.attach_image(good.hwnd(), grey(255, 1, 1), BackdropArea::Window, sharp());
    shows(&engine, good.hwnd(), [255; 3], "beside an empty area");
    draws(&engine, "still drawing", || {
        engine.set_cursor(good.hwnd(), Some([5.0, 5.0]));
    });
    engine.attach_image(bad.hwnd(), grey(255, 1, 1), BackdropArea::Window, sharp());
    shows(&engine, bad.hwnd(), [255; 3], "attached again");
}
