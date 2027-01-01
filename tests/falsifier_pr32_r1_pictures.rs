//! Glass over pictures: the brightness reading and the tone of a window at rest,
//! and translucent pictures that are scaled down while loading.
#![allow(warnings, clippy::all)]

use std::cell::RefCell;
use std::thread::sleep;
use std::time::{Duration, Instant};

use vitrum::{
    BackdropArea, BackdropImage, BackdropReading, CaptureConfig, GlassEngine, GlassOptions, Hwnd,
    LookParams, MonitorCapture, PowerPolicy, ScreenRect, ToneMode, WindowStatus,
};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, GW_HWNDPREV, GetWindow, GetWindowRect, HWND_TOPMOST,
    IsWindowVisible, SW_HIDE, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    SWP_NOZORDER, SetWindowPos, ShowWindow, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};
use windows::core::w;

const W: i32 = 120;
const H: i32 = 80;

thread_local! {
    /// The windows of this test.
    static MINE: RefCell<Vec<HWND>> = const { RefCell::new(Vec::new()) };
}

/// Puts the test's windows over those of other programs, where the engine
/// draws them. They keep their place and size.
fn raise() {
    let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
    for hwnd in MINE.with_borrow(|all| all.clone()) {
        // SAFETY: the test's own windows, removed from the list when destroyed.
        unsafe { SetWindowPos(hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, flags) }.expect("raise");
    }
}

/// A topmost window; every test has a row of the screen of its own.
struct Window(HWND);

impl Window {
    fn new(x: i32, y: i32) -> Self {
        // SAFETY: the system `STATIC` class needs no registration.
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST,
                w!("STATIC"),
                w!("vitrum-falsifier-pr32"),
                WS_POPUP,
                x,
                y,
                W,
                H,
                None,
                None,
                None,
                None,
            )
        }
        .expect("window");
        MINE.with_borrow_mut(|all| all.push(hwnd));
        let window = Self(hwnd);
        window.show(true);
        window
    }

    fn show(&self, shown: bool) {
        let command = if shown { SW_SHOWNOACTIVATE } else { SW_HIDE };
        // SAFETY: the test's own window.
        let _ = unsafe { ShowWindow(self.0, command) };
    }

    fn place(&self, x: i32, y: i32) {
        // SAFETY: the test's own window.
        unsafe { SetWindowPos(self.0, None, x, y, W, H, SWP_NOACTIVATE | SWP_NOZORDER) }
            .expect("move");
    }

    fn hwnd(&self) -> Hwnd {
        Hwnd::new(self.0.0 as isize).expect("hwnd")
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        MINE.with_borrow_mut(|all| all.retain(|&other| other != self.0));
        // SAFETY: the test's own window.
        let _ = unsafe { DestroyWindow(self.0) };
    }
}

fn within(limit: Duration, done: impl Fn() -> bool) -> bool {
    let until = Instant::now() + limit;
    while !done() {
        if Instant::now() > until {
            return false;
        }
        raise();
        sleep(Duration::from_millis(10));
    }
    true
}

/// Waits until no frame has been drawn for a while. Glass over a still picture
/// must come to rest, so never doing so is a failure.
fn at_rest(engine: &GlassEngine, what: &str) {
    let until = Instant::now() + Duration::from_secs(20);
    loop {
        raise();
        let before = engine.metrics().frames_rendered;
        sleep(Duration::from_millis(500));
        if before > 0 && engine.metrics().frames_rendered == before {
            return;
        }
        assert!(Instant::now() < until, "{what}: never at rest");
    }
}

fn look(frost: f32, tone: ToneMode) -> GlassOptions {
    GlassOptions {
        look: LookParams {
            frost,
            tint: 0.6,
            tint_color: None,
            refraction: 0.0,
            dispersion: 0.0,
            saturation: 1.0,
            rim_light: 0.0,
            grain: 0.0,
            tone,
            ..LookParams::default()
        },
        cursor_sheen: 0.0,
        ..GlassOptions::default()
    }
}

/// `left` beside `right`, one texel per screen pixel.
fn halves(left: [u8; 3], right: [u8; 3]) -> BackdropImage {
    let (w, h) = (4 * W as usize, H as usize);
    let rgba: Vec<u8> = (0..w * h)
        .flat_map(|i| {
            let [r, g, b] = if i % w < w / 2 { left } else { right };
            [r, g, b, 255]
        })
        .collect();
    BackdropImage::from_rgba(w as u32, h as u32, &rgba).expect("picture")
}

/// Whether `reading` is that of a backdrop of the one colour `rgb`.
fn reads(reading: BackdropReading, rgb: [u8; 3]) -> bool {
    let want = rgb.map(|c| f32::from(c) / 255.0);
    let luma = 0.2126 * want[0] + 0.7152 * want[1] + 0.0722 * want[2];
    (reading.luma - luma).abs() < 0.05
        && (0..3).all(|i| (reading.dominant_rgb[i] - want[i]).abs() < 0.05)
}

#[test]
fn the_reading_follows_a_window_moved_over_a_fixed_picture() {
    let engine = GlassEngine::start(PowerPolicy::default());
    let (x, y) = (20, 20);
    let win = Window::new(x + W / 2, y);
    let area = BackdropArea::Screen(ScreenRect::from_xywh(x, y, 4 * W, H));
    let picture = halves([0; 3], [255; 3]);
    engine.attach_image(win.hwnd(), picture, area, look(0.0, ToneMode::Auto));
    let reading = || engine.backdrop_reading(win.hwnd());
    assert!(
        within(Duration::from_secs(10), || reads(reading(), [0; 3])),
        "over black: {:?}",
        reading()
    );
    at_rest(&engine, "over black");
    win.place(x + 5 * W / 2, y);
    assert!(
        within(Duration::from_secs(10), || {
            reads(reading(), [255; 3]) && reading().prefers_light_ui
        }),
        "moved from black to white: {:?}",
        reading()
    );
}

#[test]
fn every_way_to_another_part_of_the_picture_ends_with_its_reading() {
    let engine = GlassEngine::start(PowerPolicy::default());
    let (x, y) = (20, 120);
    let (from, to) = (x + W / 2, x + 5 * W / 2);
    let area = BackdropArea::Screen(ScreenRect::from_xywh(x, y, 4 * W, H));
    let black = [0; 3];
    let white = [255; 3];
    // As bright as each other, so only the colour tells them apart.
    let (red, green) = ([255, 0, 0], [0, 76, 0]);
    let mut wrong = Vec::new();
    let mut ran = 0;
    for frost in [0.0, 0.5] {
        for (left, right) in [(black, white), (white, black), (red, green), (red, red)] {
            for way in ["moved", "moved while hidden", "dragged"] {
                let case = format!("frost {frost}, {left:?} to {right:?}, {way}");
                let win = Window::new(from, y);
                let hwnd = win.hwnd();
                let picture = halves(left, right);
                engine.attach_image(hwnd, picture, area, look(frost, ToneMode::Auto));
                let reading = || engine.backdrop_reading(hwnd);
                assert!(
                    within(Duration::from_secs(10), || reads(reading(), left)),
                    "{case}: before: {:?}",
                    reading()
                );
                at_rest(&engine, &case);
                match way {
                    "moved" => win.place(to, y),
                    "moved while hidden" => {
                        win.show(false);
                        assert!(
                            within(Duration::from_secs(5), || matches!(
                                engine.status(hwnd),
                                Some(WindowStatus::Paused(_))
                            )),
                            "{case}: paused"
                        );
                        win.place(to, y);
                        win.show(true);
                    }
                    _ => {
                        for step in 1..=3 {
                            win.place(from + (to - from) * step / 3, y);
                            sleep(Duration::from_millis(60));
                        }
                    }
                }
                if !within(Duration::from_secs(6), || reads(reading(), right)) {
                    wrong.push(format!("{case}: {:?}", reading()));
                }
                // The glass still comes to rest, and the reading stays.
                at_rest(&engine, &case);
                if left == right {
                    assert!(reads(reading(), right), "{case}: {:?}", reading());
                }
                let running = || engine.status(hwnd) == Some(WindowStatus::Running);
                assert!(within(Duration::from_secs(5), running), "{case}: running");
                engine.detach(hwnd);
                assert!(
                    within(Duration::from_secs(5), || engine.status(hwnd).is_none()),
                    "{case}: detach"
                );
                ran += 1;
            }
        }
    }
    assert_eq!(ran, 24);
    assert!(
        wrong.is_empty(),
        "{} of {ran} readings are not those of the part behind the window:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}

/// The colour (BGR) the user sees in the middle of `win`, twice the same.
fn seen(win: &Window) -> [u8; 3] {
    let mut last = None;
    for _ in 0..40 {
        raise();
        sleep(Duration::from_millis(50));
        let clear = !covered(win);
        let now = Some(look_at(win)).filter(|_| clear && !covered(win));
        if now.is_some() && last == now {
            return now.expect("checked");
        }
        last = now;
    }
    panic!("covered by another program, or the screen never comes to rest");
}

/// Whether a window above `win` lies over its middle.
fn covered(win: &Window) -> bool {
    let (x, y) = middle(win);
    let mut above = win.0;
    // SAFETY: windows are only asked for their place; one that is gone ends the walk.
    while let Ok(next) = unsafe { GetWindow(above, GW_HWNDPREV) } {
        let mut rect = RECT::default();
        let shown =
            unsafe { IsWindowVisible(next).as_bool() && GetWindowRect(next, &mut rect).is_ok() };
        if shown && (rect.left..rect.right).contains(&x) && (rect.top..rect.bottom).contains(&y) {
            return true;
        }
        above = next;
    }
    false
}

fn middle(win: &Window) -> (i32, i32) {
    let mut rect = RECT::default();
    // SAFETY: the test's own window; `rect` is a valid out-pointer.
    unsafe { GetWindowRect(win.0, &mut rect) }.expect("rect");
    (rect.left + W / 2, rect.top + H / 2)
}

fn look_at(win: &Window) -> [u8; 3] {
    let config = CaptureConfig {
        excluded_windows: Vec::new(),
        ..CaptureConfig::default()
    };
    let capture = MonitorCapture::start_for_window(Some(win.hwnd()), config).expect("capture");
    let frame = capture.next_frame(Duration::from_secs(5)).expect("frame");
    let (x, y) = middle(win);
    let texel = ScreenRect::from_xywh(x, y, 1, 1);
    let (_, pixels) = capture.readback_screen_rect(&frame, texel).expect("read");
    [pixels[0], pixels[1], pixels[2]]
}

/// Keeps the worker busy for longer than the gap it takes for a sleep of the
/// computer, so that it rebuilds the renderer of every window.
fn sleep_and_wake(engine: &GlassEngine, y: i32) {
    let busy = Window::new(20 + 5 * 130, y);
    let heavy = BackdropImage::from_bgra(4096, 4096, &vec![90; 4096 * 4096 * 4]).expect("picture");
    let options = look(0.0, ToneMode::Dark);
    engine.attach_image(busy.hwnd(), heavy.clone(), BackdropArea::Window, options);
    let running = || engine.status(busy.hwnd()) == Some(WindowStatus::Running);
    assert!(within(Duration::from_secs(10), running), "the busy window");
    let (mut rounds, mut seen) = (4, Vec::new());
    for _ in 0..12 {
        raise();
        for _ in 0..rounds {
            engine.attach_image(busy.hwnd(), heavy.clone(), BackdropArea::Window, options);
        }
        // The worker publishes once a turn, so the longest silence is one turn.
        let begun = Instant::now();
        let (mut last, mut at, mut longest) = (engine.metrics(), begun, Duration::ZERO);
        while begun.elapsed() < Duration::from_secs(60)
            && !(longest > Duration::from_millis(100)
                && begun.elapsed() > longest + Duration::from_millis(600))
        {
            sleep(Duration::from_millis(2));
            let now = engine.metrics();
            if now != last {
                longest = longest.max(at.elapsed());
                (last, at) = (now, Instant::now());
            }
        }
        if longest > Duration::from_millis(5600) {
            engine.detach(busy.hwnd());
            return;
        }
        seen.push((rounds, longest));
        let grow = 7.5 / longest.as_secs_f64().max(0.02);
        rounds = ((f64::from(rounds) * grow).ceil() as i32).clamp(4, 4000);
    }
    panic!("the worker was never busy for long enough: {seen:?}");
}

/// Attaches one window per case, lets the computer "sleep", and compares what is
/// on the screen at rest before and after.
fn same_after_waking(y: i32, vibrancy: f32, cases: &[(&str, [u8; 3], ToneMode, f32)]) {
    let engine = GlassEngine::start(PowerPolicy::default());
    engine.set_vibrancy(vibrancy);
    let windows: Vec<Window> = (0..cases.len())
        .map(|i| Window::new(20 + 130 * i as i32, y))
        .collect();
    for (win, (case, rgb, tone, frost)) in windows.iter().zip(cases) {
        let options = look(*frost, *tone);
        let picture = BackdropImage::solid(*rgb);
        engine.attach_image(win.hwnd(), picture, BackdropArea::Window, options);
        let reading = || engine.backdrop_reading(win.hwnd());
        assert!(
            within(Duration::from_secs(10), || reads(reading(), *rgb)),
            "{case}: {:?}",
            reading()
        );
    }
    at_rest(&engine, "before");
    let before: Vec<[u8; 3]> = windows.iter().map(seen).collect();
    sleep_and_wake(&engine, y);
    for (win, (case, ..)) in windows.iter().zip(cases) {
        let running = || engine.status(win.hwnd()) == Some(WindowStatus::Running);
        assert!(
            within(Duration::from_secs(10), running),
            "{case}: running again"
        );
    }
    at_rest(&engine, "after");
    let mut wrong = Vec::new();
    for ((win, (case, ..)), before) in windows.iter().zip(cases).zip(before) {
        let after = seen(win);
        println!("{case}: {before:?} -> {after:?}");
        if (0..3).any(|i| before[i].abs_diff(after[i]) > 4) {
            wrong.push(format!("{case}: BGR {before:?} became {after:?}"));
        }
    }
    assert!(
        wrong.is_empty(),
        "other colours after waking up:\n{}",
        wrong.join("\n")
    );
}

#[test]
fn glass_over_a_white_picture_keeps_its_tone_after_sleep() {
    let cases = [("white, auto tone", [255; 3], ToneMode::Auto, 0.0)];
    same_after_waking(240, 0.0, &cases);
}

#[test]
fn every_picture_window_looks_the_same_after_sleep() {
    let cases = [
        ("white, auto tone", [255, 255, 255], ToneMode::Auto, 0.5),
        ("black, auto tone", [0, 0, 0], ToneMode::Auto, 0.0),
        ("red, dark tone", [255, 0, 0], ToneMode::Dark, 0.5),
        ("blue, light tone", [0, 0, 255], ToneMode::Light, 0.0),
    ];
    same_after_waking(340, 1.0, &cases);
}

#[test]
fn keeps_fixed_tones_without_vibrancy_the_same_after_sleep() {
    let cases = [
        ("white, dark tone", [255, 255, 255], ToneMode::Dark, 0.0),
        ("red, light tone", [255, 0, 0], ToneMode::Light, 0.5),
    ];
    same_after_waking(440, 0.0, &cases);
}

/// A 32 bit BMP with alpha (V5 header), top row first.
fn bmp(w: u32, h: u32, pixel: impl Fn(u32, u32) -> [u8; 4]) -> Vec<u8> {
    let mut out = b"BM".to_vec();
    for v in [
        138 + w * h * 4,
        0,
        138,
        124,
        w,
        (-(h as i32)) as u32,
        1 | (32 << 16),
        3,
        w * h * 4,
        0,
        0,
        0,
        0,
        0x00FF_0000,
        0x0000_FF00,
        0x0000_00FF,
        0xFF00_0000,
        0x7352_4742,
    ] {
        out.extend(v.to_le_bytes());
    }
    out.resize(138, 0);
    for y in 0..h {
        for x in 0..w {
            out.extend(pixel(x, y));
        }
    }
    out
}

/// Loads a picture of alternating columns `a` and `b` (BGRA).
fn striped(name: &str, width: u32, a: [u8; 4], b: [u8; 4]) -> BackdropImage {
    let dir = std::env::temp_dir().join(format!("vitrum-pr32-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("folder");
    let path = dir.join("p.bmp");
    let bytes = bmp(width, 8, |x, _| if x % 2 == 0 { a } else { b });
    std::fs::write(&path, bytes).expect("write");
    let image = BackdropImage::from_file(&path);
    std::fs::remove_dir_all(&dir).expect("clean up");
    image.expect("picture")
}

/// The pixel laid over black, as `BackdropImage` promises.
fn over_black(p: [u8; 4]) -> [f64; 3] {
    [0, 1, 2].map(|i| f64::from(p[i]) * f64::from(p[3]) / 255.0)
}

#[test]
fn keeps_a_large_picture_that_is_black_over_black_loads_black() {
    // Invisible white beside opaque black: over black, every pixel is black.
    let image = striped("black", 8192, [255, 255, 255, 0], [0, 0, 0, 255]);
    assert_eq!((image.width(), image.height()), (4096, 4));
    let brightest = image.bgra().as_chunks::<4>().0.iter().map(|p| p[0]).max();
    assert!(brightest <= Some(2), "brightest pixel: {brightest:?}");
}

#[test]
fn keeps_mixing_what_the_pixels_show_and_not_what_they_hide() {
    let pixels = [
        [255, 255, 255, 0],
        [0, 0, 0, 255],
        [255, 255, 255, 255],
        [0, 0, 255, 128],
        [255, 0, 0, 0],
        [40, 200, 90, 255],
        [0, 0, 0, 0],
        [200, 100, 50, 64],
    ];
    let mut wrong = Vec::new();
    let mut ran = 0;
    for (i, a) in pixels.into_iter().enumerate() {
        for (j, b) in pixels.into_iter().enumerate() {
            // Not scaled: every pixel exactly in its place.
            let small = striped(&format!("s{i}-{j}"), 4, a, b);
            for (x, p) in small.bgra().as_chunks::<4>().0.iter().enumerate() {
                let want = over_black(if x % 2 == 0 { a } else { b });
                assert!(
                    (0..3).all(|c| (f64::from(p[c]) - want[c]).abs() <= 1.0),
                    "{a:?} {b:?}: small picture, {p:?}"
                );
            }
            // Scaled by half: each pixel is one `a` and one `b`.
            let image = striped(&format!("l{i}-{j}"), 8192, a, b);
            assert_eq!((image.width(), image.height()), (4096, 4));
            let (shown_a, shown_b) = (over_black(a), over_black(b));
            let want = [0, 1, 2].map(|c| (shown_a[c] + shown_b[c]) / 2.0);
            let got = image.bgra()[(4096 + 2048) * 4..][..4].to_vec();
            if (0..3).any(|c| (f64::from(got[c]) - want[c]).abs() > 3.0) || got[3] != 255 {
                wrong.push(format!("{a:?} beside {b:?}: {got:?}, not {want:?}"));
            }
            ran += 1;
        }
    }
    assert_eq!(ran, 64);
    assert!(
        wrong.is_empty(),
        "{} of {ran} pairs:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}
