#![allow(warnings, clippy::all)]
//! Readings stay smooth and come to rest, and a closed capture gives its handles back.

use std::sync::{Mutex, MutexGuard, Once, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use vitrum::{
    BackdropArea, BackdropImage, BackdropReading, CaptureConfig, CapturedFrame, GlassEngine,
    GlassOptions, Hwnd, LookParams, MonitorCapture, PowerPolicy, ScreenRect, WindowStatus,
};
use windows::Win32::Foundation::{COLORREF, HWND, RECT};
use windows::Win32::Graphics::Gdi::{
    CreateSolidBrush, DeleteObject, FillRect, GdiFlush, GetDC, ReleaseDC,
};
use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessHandleCount};
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, DispatchMessageW, MSG, PM_REMOVE, PeekMessageW, SW_HIDE,
    SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER, SetWindowPos, ShowWindow,
    WINDOW_EX_STYLE, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_POPUP,
};
use windows_core::w;

const LEFT: i32 = 560;
const TOP: i32 = 400;
const WIDE: i32 = 420;
const HIGH: i32 = 300;

fn one_at_a_time() -> MutexGuard<'static, ()> {
    static TURN: Mutex<()> = Mutex::new(());
    static AWARE: Once = Once::new();
    AWARE.call_once(|| {
        let _ =
            unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    });
    TURN.lock().unwrap_or_else(PoisonError::into_inner)
}

fn pump(wait: u64) {
    let end = Instant::now() + Duration::from_millis(wait);
    loop {
        let mut msg = MSG::default();
        while unsafe { PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE) }.as_bool() {
            unsafe { DispatchMessageW(&msg) };
        }
        if Instant::now() >= end {
            return;
        }
        thread::sleep(Duration::from_millis(1));
    }
}

struct Window(HWND);

impl Window {
    fn new(extra: WINDOW_EX_STYLE, (x, y, w, h): (i32, i32, i32, i32)) -> Self {
        let style = WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | extra;
        let window = unsafe {
            CreateWindowExW(
                style,
                w!("STATIC"),
                w!("vitrum-falsifier-pr21"),
                WS_POPUP,
                x,
                y,
                w,
                h,
                None,
                None,
                None,
                None,
            )
        };
        Self(window.expect("create the test window"))
    }

    fn canvas() -> Self {
        let window = Self::new(WINDOW_EX_STYLE(0), (LEFT, TOP, WIDE, HIGH));
        window.show(true);
        window
    }

    fn id(&self) -> Hwnd {
        Hwnd::new(self.0.0 as isize).expect("non-null window")
    }

    fn show(&self, visible: bool) {
        let how = if visible { SW_SHOWNOACTIVATE } else { SW_HIDE };
        let _ = unsafe { ShowWindow(self.0, how) };
    }

    /// Over the middle of column `to` of the picture.
    fn move_over(&self, to: usize) {
        let flags = SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE;
        let x = 40 + 10 + COLUMN * to as i32;
        unsafe { SetWindowPos(self.0, None, x, TOP + 90, 0, 0, flags) }.expect("move the window");
    }

    fn paint(&self, color: [u8; 3]) {
        self.fill((0, 0, WIDE, HIGH), color);
    }

    fn fill(&self, (left, top, right, bottom): (i32, i32, i32, i32), [r, g, b]: [u8; 3]) {
        let all = RECT {
            left,
            top,
            right,
            bottom,
        };
        let color = u32::from(r) | u32::from(g) << 8 | u32::from(b) << 16;
        pump(0);
        unsafe {
            let dc = GetDC(Some(self.0));
            let brush = CreateSolidBrush(COLORREF(color));
            FillRect(dc, &all, brush);
            let _ = DeleteObject(brush.into());
            ReleaseDC(Some(self.0), dc);
            let _ = GdiFlush();
        }
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        let _ = unsafe { DestroyWindow(self.0) };
    }
}

/// Largest distance of a settled channel from the real one.
const NEAR: f32 = 0.06;
/// Time a shown window has to settle; the smoothing needs about 20 readings.
const SETTLE: Duration = Duration::from_secs(10);
const LIMIT: Duration = Duration::from_secs(90);

fn is_near(reading: BackdropReading, [r, g, b]: [u8; 3]) -> bool {
    let want = [r, g, b].map(|v| f32::from(v) / 255.0);
    let luma = 0.2126 * want[0] + 0.7152 * want[1] + 0.0722 * want[2];
    (reading.luma - luma).abs() <= NEAR
        && (0..3).all(|i| (reading.dominant_rgb[i] - want[i]).abs() <= NEAR)
}

/// The first reading near `want`, or the last one when it does not come. Only time in which the
/// window is drawn counts, as another program may cover it.
fn reading_after(engine: &GlassEngine, glass: &Window, want: [u8; 3]) -> BackdropReading {
    let start = Instant::now();
    let mut shown = Duration::ZERO;
    loop {
        let reading = engine.backdrop_reading(glass.id());
        if is_near(reading, want) || shown >= SETTLE {
            return reading;
        }
        assert!(start.elapsed() < LIMIT, "the glass window stays covered");
        let turn = Instant::now();
        pump(2);
        if engine.status(glass.id()) == Some(WindowStatus::Running) {
            shown += turn.elapsed();
        }
    }
}

/// Waits until no frame is drawn for a second.
fn rest(case: &str, engine: &GlassEngine) {
    let start = Instant::now();
    let mut quiet = (engine.metrics().frames_rendered, Instant::now());
    while quiet.1.elapsed() < Duration::from_secs(1) {
        assert!(start.elapsed() < LIMIT, "{case}: still draws");
        pump(5);
        let drawn = engine.metrics().frames_rendered;
        if drawn != quiet.0 {
            quiet = (drawn, Instant::now());
        }
    }
}

const COLUMN: i32 = 120;

/// A picture of one column per colour, as wide as on the screen.
fn columns(colours: &[[u8; 3]]) -> (BackdropImage, BackdropArea) {
    let width = COLUMN * colours.len() as i32;
    let mut pixels = Vec::new();
    for _ in 0..HIGH {
        for [r, g, b] in colours {
            for _ in 0..COLUMN {
                pixels.extend([*r, *g, *b, 255]);
            }
        }
    }
    let image = BackdropImage::from_rgba(width as u32, HIGH as u32, &pixels).expect("a picture");
    let area = ScreenRect::from_xywh(40, TOP, width, HIGH);
    (image, BackdropArea::Screen(area))
}

const BLACK: [u8; 3] = [0, 0, 0];
const WHITE: [u8; 3] = [255, 255, 255];
const RED: [u8; 3] = [255, 0, 0];
const BLUE: [u8; 3] = [0, 0, 255];
/// As bright as `RED`.
const RED_GREY: [u8; 3] = [54, 54, 54];
/// As bright as `BLUE`.
const BLUE_GREY: [u8; 3] = [18, 18, 18];
const COLOURS: [[u8; 3]; 6] = [BLACK, WHITE, RED, BLUE, RED_GREY, BLUE_GREY];

/// Glass over a fixed picture of `COLOURS`: no capture, and nothing else can change it.
fn over_picture(look: LookParams) -> (GlassEngine, Window) {
    let (image, area) = columns(&COLOURS);
    let engine = GlassEngine::start(PowerPolicy::default());
    engine.set_follow_system_prefs(false);
    let glass = Window::new(WS_EX_NOREDIRECTIONBITMAP, (0, 0, 100, 80));
    glass.move_over(0);
    glass.show(true);
    let options = GlassOptions {
        look,
        ..GlassOptions::default()
    };
    engine.attach_image(glass.id(), image, area, options);
    (engine, glass)
}

/// Changes of brightness arrive smoothly, not at once, and drawing then stops.
#[test]
fn keeps_smooth_readings_that_come_to_rest() {
    let _turn = one_at_a_time();
    for vibrancy in [0.0, 1.0] {
        let (engine, glass) = over_picture(LookParams::default());
        engine.set_vibrancy(vibrancy);
        assert!(is_near(reading_after(&engine, &glass, BLACK), BLACK));
        rest("black", &engine);
        for (to, want) in [(1, WHITE), (0, BLACK), (1, WHITE)] {
            glass.move_over(to);
            let start = Instant::now();
            let mut between = false;
            while !is_near(engine.backdrop_reading(glass.id()), want) {
                assert!(
                    start.elapsed() < LIMIT,
                    "vibrancy {vibrancy}: never {want:?}"
                );
                between |= (0.1..0.9).contains(&engine.backdrop_reading(glass.id()).luma);
                pump(1);
            }
            assert!(between, "vibrancy {vibrancy}: jumped to {want:?}");
            rest(&format!("vibrancy {vibrancy}, {want:?}"), &engine);
            assert!(is_near(engine.backdrop_reading(glass.id()), want));
        }
    }
}

fn handles() -> u32 {
    let mut count = 0;
    unsafe { GetProcessHandleCount(GetCurrentProcess(), &mut count) }.expect("count handles");
    count
}

/// Closing captures that still have frames queued or held gives their handles back.
#[test]
fn keeps_closed_captures_from_holding_handles() {
    let _turn = one_at_a_time();
    let canvas = Window::canvas();
    let round = || {
        let config = CaptureConfig::default();
        let capture = MonitorCapture::start_for_window(None, config).expect("capture the screen");
        let held = capture
            .next_frame(Duration::from_secs(10))
            .expect("a frame");
        for i in 0..6 {
            canvas.paint([i * 40, 9, 9]);
            pump(17);
        }
        drop(capture);
        drop(held);
    };
    // The first rounds also load what the process keeps.
    (0..6).for_each(|_| round());
    let before = handles();
    (0..20).for_each(|_| round());
    let start = Instant::now();
    while handles() > before + 40 {
        let now = handles();
        assert!(
            start.elapsed() < Duration::from_secs(20),
            "{before} handles became {now}"
        );
        pump(50);
    }
}
