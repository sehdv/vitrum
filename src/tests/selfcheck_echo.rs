//! Over a still screen the glass stops drawing, although each present brings a new captured
//! frame, and a real change behind it is still drawn. A real window over a window of the test's
//! own, on the primary monitor.
//!
//! Other programs may change something beside the glass, hidden under the still window or not.
//! Such a frame lists an area in reach outside the glass and is drawn at once, so where rest is
//! asserted those presents do not count. An echo never lists one.

use std::io::Write;
use std::sync::{Mutex, Once, PoisonError};
use std::thread::sleep;

use windows::Win32::Foundation::COLORREF;
use windows::Win32::Graphics::Gdi::{
    CreateSolidBrush, DeleteObject, FillRect, GdiFlush, GetDC, ReleaseDC,
};
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize};
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, DispatchMessageW, GetWindowRect, MSG, PM_REMOVE, PeekMessageW,
    SW_SHOWNOACTIVATE, ShowWindow, WINDOW_EX_STYLE, WINDOW_STYLE, WS_EX_NOACTIVATE,
    WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_OVERLAPPEDWINDOW, WS_POPUP,
};
use windows_core::{Interface, w};

use super::*;

const GREY: u32 = 0x0080_8080;

/// Top left of the still window; the glass is at `GLASS` inside it.
const STILL: (i32, i32) = (1300, 300);
const GLASS: (i32, i32, i32, i32) = (80, 80, 160, 200);

/// The WinRT apartment ends with the last thread in it, while the factories cached by the
/// `windows` crate live on: a capture on a later thread then crashes. This thread never ends.
fn keep_apartment() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let (ready, started) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            // SAFETY: Joins the multithreaded apartment; the thread is parked for good.
            unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.expect("RoInitialize");
            ready.send(()).expect("test thread waits");
            loop {
                std::thread::park();
            }
        });
        started.recv().expect("apartment");
    });
}

/// Held by each test with windows, so that none paints while another measures.
static SCREEN: Mutex<()> = Mutex::new(());

struct Popup(HWND);

impl Popup {
    fn show(
        (x, y, w, h): (i32, i32, i32, i32),
        (style, extra): (WINDOW_STYLE, WINDOW_EX_STYLE),
    ) -> Self {
        // SAFETY: A system window class; the thread is made DPI aware for physical pixels.
        unsafe {
            SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let hwnd = CreateWindowExW(
                extra | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                w!("STATIC"),
                None,
                style,
                x,
                y,
                w,
                h,
                None,
                None,
                None,
                None,
            )
            .expect("create test window");
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            Self(hwnd)
        }
    }

    fn hwnd(&self) -> Hwnd {
        Hwnd::new(self.0.0 as isize).expect("non-null HWND")
    }
}

impl Drop for Popup {
    fn drop(&mut self) {
        // SAFETY: Owned window of this thread.
        let _ = unsafe { DestroyWindow(self.0) };
    }
}

struct Rig {
    renderer: GlassRenderer,
    glass: Popup,
    still: Popup,
    colors: u32,
    /// Time of each `render_frame` call that skipped a frame with a change in reach.
    echoes: Vec<Duration>,
}

impl Rig {
    fn new() -> Option<Self> {
        let style = (WS_POPUP, WS_EX_NOREDIRECTIONBITMAP);
        Self::with(STILL, GLASS, style)
    }

    /// A still window at `at` and the glass of `style` at `glass` inside it.
    fn with(
        at: (i32, i32),
        glass: (i32, i32, i32, i32),
        style: (WINDOW_STYLE, WINDOW_EX_STYLE),
    ) -> Option<Self> {
        let still = Popup::show((at.0, at.1, 480, 360), (WS_POPUP, WINDOW_EX_STYLE(0)));
        pump();
        if let Err(err) =
            MonitorCapture::start_for_window(Some(still.hwnd()), CaptureConfig::default())
        {
            // Written to the handle itself, which the test harness does not capture.
            let _ = writeln!(
                std::io::stderr(),
                "SKIPPED selfcheck_echo: no screen capture: {err}"
            );
            return None;
        }
        paint(&still, (0, 0, 480, 360), GREY);
        let (x, y, w, h) = glass;
        let glass = Popup::show((at.0 + x, at.1 + y, w, h), style);
        pump();
        let renderer = GlassRenderer::attach(
            glass.hwnd(),
            CaptureConfig::default(),
            GlassOptions::default(),
        )
        .expect("attach");
        Some(Self {
            renderer,
            glass,
            still,
            colors: 0,
            echoes: Vec::new(),
        })
    }

    /// One `render_frame` call; checks what a skipped frame leaves behind. `None` without a
    /// present, else whether another program's change caused it.
    fn step(&mut self) -> Option<bool> {
        pump();
        let texture = |r: &GlassRenderer| r.last_frame.as_ref().map(|f| f.texture().as_raw());
        let before = texture(&self.renderer);
        let state = |r: &GlassRenderer| (r.last_window_rect, r.has_rendered_once, r.dirty);
        let state_before = state(&self.renderer);
        let start = Instant::now();
        let drawn = self
            .renderer
            .render_frame(Some(Duration::from_secs(2)))
            .expect("render_frame");
        let took = start.elapsed();
        let new_frame = texture(&self.renderer) != before;
        let (rect, _, dirty) = state_before;
        let Some((frame, rect)) = self.renderer.last_frame.as_ref().zip(rect) else {
            return drawn.then_some(false);
        };
        let size = (frame.width(), frame.height());
        let (areas, monitor) = (frame.dirty_regions(), frame.monitor_rect());
        if drawn {
            return Some(new_frame && !dirty && !may_be_echo(areas, rect, monitor, size));
        }
        if new_frame {
            assert_eq!(state(&self.renderer), state_before);
            if dirty_regions_intersect_window(areas, rect, monitor, size, DEFAULT_BLUR_HALO_PX) {
                self.echoes.push(took);
            }
        }
        None
    }

    /// The times at which frames were presented during `time` for no one else's change.
    fn run(&mut self, time: Duration) -> Vec<Duration> {
        let start = Instant::now();
        let mut presented = Vec::new();
        while start.elapsed() < time {
            if self.step() == Some(false) {
                presented.push(start.elapsed());
            }
            sleep(Duration::from_millis(8));
        }
        presented
    }

    fn drawn_within(&mut self, time: Duration) -> bool {
        let start = Instant::now();
        while start.elapsed() < time {
            if self.step().is_some() {
                return true;
            }
            sleep(Duration::from_millis(4));
        }
        false
    }

    /// Runs until nothing was presented for a second.
    fn settle(&mut self, case: &str) {
        let deadline = Instant::now() + Duration::from_secs(10);
        while !self.run(Duration::from_secs(1)).is_empty() {
            assert!(Instant::now() < deadline, "{case}: still drawing");
        }
    }

    /// Paints a square of the still window in a colour it did not have before.
    fn change(&mut self, (x, y, side): (i32, i32, i32)) {
        self.colors += 1;
        let color = self.colors.wrapping_mul(0x003F_1F07) & 0x00FF_FFFF;
        paint(&self.still, (x, y, side, side), color);
    }
}

fn pump() {
    let mut msg = MSG::default();
    // SAFETY: `msg` is a valid out-slot for this thread's own queue.
    unsafe {
        while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
            DispatchMessageW(&msg);
        }
    }
}

fn paint(window: &Popup, (x, y, w, h): (i32, i32, i32, i32), color: u32) {
    pump();
    let rect = RECT {
        left: x,
        top: y,
        right: x + w,
        bottom: y + h,
    };
    // SAFETY: Our own window, its DC and a brush, all released here.
    unsafe {
        let dc = GetDC(Some(window.0));
        let brush = CreateSolidBrush(COLORREF(color));
        FillRect(dc, &rect, brush);
        let _ = DeleteObject(brush.into());
        ReleaseDC(Some(window.0), dc);
        let _ = GdiFlush();
    }
}

/// Under the glass (80..240 x 80..280) and in its margin, as squares of 1 and of 20 pixels.
const PLACES: [(i32, i32); 6] = [
    (150, 170),
    (82, 82),
    (55, 170),
    (150, 52),
    (245, 170),
    (150, 285),
];

/// One test, so that no case paints while another measures.
#[test]
fn the_glass_rests_over_a_still_screen_and_follows_every_change() {
    let _screen = SCREEN.lock().unwrap_or_else(PoisonError::into_inner);
    keep_apartment();
    let Some(mut rig) = Rig::new() else {
        return;
    };
    assert!(rig.drawn_within(Duration::from_secs(5)), "no first frame");

    for round in 0..5 {
        rig.change((150, 170, 20));
        let presented = rig.run(Duration::from_secs(5));
        assert!(!presented.is_empty(), "round {round}: change not drawn");
        let late = presented.iter().filter(|t| t.as_secs() >= 3).count();
        assert_eq!(late, 0, "round {round}: presented at {presented:?}");
    }

    let mut missed = Vec::new();
    for side in [1, 20] {
        for (x, y) in PLACES {
            for with_echo in [false, true] {
                let case = format!("{side}px at {x},{y}, with echo {with_echo}");
                rig.settle(&case);
                if with_echo {
                    rig.change((110, 110, 4));
                    assert!(rig.drawn_within(Duration::from_secs(1)), "{case}: first");
                }
                rig.change((x, y, side));
                if !rig.drawn_within(Duration::from_secs(1)) {
                    missed.push(case);
                }
            }
        }
    }
    assert!(missed.is_empty(), "not drawn: {missed:#?}");

    // Outside the margin.
    rig.settle("outside");
    for place in [(20, 170, 20), (150, 10, 20), (300, 170, 20), (150, 330, 20)] {
        rig.change(place);
        let presented = rig.run(Duration::from_millis(500));
        assert!(presented.is_empty(), "{place:?}: {presented:?}");
    }

    // The old colour is a change again: the copy follows every drawn frame.
    for _ in 0..3 {
        paint(&rig.still, (150, 170, 20, 20), 0x0000_00FF);
        assert!(rig.drawn_within(Duration::from_secs(1)), "new colour");
        rig.settle("new colour");
        paint(&rig.still, (150, 170, 20, 20), GREY);
        assert!(rig.drawn_within(Duration::from_secs(1)), "old colour");
        rig.settle("old colour");
    }

    // A redraw of our own cause: once, and its echo is compared with it.
    for luma in [0.9, 0.1, 0.7] {
        rig.renderer.set_backdrop_luma(luma);
        let presented = rig.run(Duration::from_secs(1));
        assert_eq!(presented.len(), 1, "luma {luma}: {presented:?}");
    }

    let mut times = std::mem::take(&mut rig.echoes);
    assert!(!times.is_empty(), "no echo was seen");
    times.sort_unstable();
    let _ = writeln!(
        std::io::stderr(),
        "selfcheck_echo: {} skipped echoes, median {:?}, worst {:?}",
        times.len(),
        times[times.len() / 2],
        times[times.len() - 1]
    );

    // Without the comparison an echo is drawn as before.
    rig.renderer.same_pixels = None;
    let echo_drawn = (0..5).any(|i| {
        rig.renderer
            .set_backdrop_luma(if i % 2 == 0 { 0.2 } else { 0.8 });
        rig.run(Duration::from_secs(1)).len() > 1
    });
    assert!(echo_drawn, "no echo draw without the comparison");
}

/// The list entries of the last frame that lie in reach of the glass but not inside its whole
/// window, title bar and borders too: only another program makes those. Not from `may_be_echo`.
fn foreign(rig: &Rig) -> bool {
    let frame = rig.renderer.last_frame.as_ref().expect("frame");
    let mut window = RECT::default();
    // SAFETY: Our own window and a valid out-slot.
    unsafe { GetWindowRect(rig.glass.0, &mut window) }.expect("GetWindowRect");
    let monitor = frame.monitor_rect();
    let client = query_client_screen_rect(rig.glass.hwnd()).expect("client");
    frame.dirty_regions().is_some_and(|areas| {
        areas.iter().any(|a| {
            let (left, top) = (
                i64::from(monitor.left) + i64::from(a.x),
                i64::from(monitor.top) + i64::from(a.y),
            );
            let inside = left >= i64::from(window.left)
                && top >= i64::from(window.top)
                && left + i64::from(a.width) <= i64::from(window.right)
                && top + i64::from(a.height) <= i64::from(window.bottom);
            !inside
                && dirty_regions_intersect_window(
                    Some(std::slice::from_ref(a)),
                    client,
                    monitor,
                    (frame.width(), frame.height()),
                    DEFAULT_BLUR_HALO_PX,
                )
        })
    })
}

#[test]
fn every_kind_of_glass_window_rests_and_follows_a_change() {
    let _screen = SCREEN.lock().unwrap_or_else(PoisonError::into_inner);
    keep_apartment();
    let none = WINDOW_EX_STYLE(0);
    let bare = WS_EX_NOREDIRECTIONBITMAP;
    let framed = WS_OVERLAPPEDWINDOW;
    let at = STILL;
    let cases = [
        (
            "popup with a redirection bitmap",
            at,
            GLASS,
            (WS_POPUP, none),
        ),
        ("title bar", at, GLASS, (framed, none)),
        ("title bar, no bitmap", at, GLASS, (framed, bare)),
        ("odd size", at, (81, 83, 151, 97), (WS_POPUP, bare)),
        ("one pixel wide", at, (100, 80, 1, 200), (WS_POPUP, bare)),
        (
            "off the left edge",
            (0, 540),
            (-60, 80, 160, 200),
            (WS_POPUP, bare),
        ),
    ];
    let mut failed = Vec::new();
    for (name, at, glass, style) in cases {
        let Some(mut rig) = Rig::with(at, glass, style) else {
            return;
        };
        assert!(rig.drawn_within(Duration::from_secs(5)), "{name}: no frame");
        let mut own = Vec::new();
        for _ in 0..3 {
            // Under the glass for all but the narrow one, which has it in the margin.
            let side = glass.0.max(0) + 5;
            rig.change((side, glass.1 + 45, 20));
            assert!(rig.drawn_within(Duration::from_secs(1)), "{name}: change");
            let start = Instant::now();
            while start.elapsed() < Duration::from_secs(3) {
                if rig.step().is_some() && start.elapsed().as_secs() >= 1 && !foreign(&rig) {
                    let frame = rig.renderer.last_frame.as_ref().expect("frame");
                    // Only the areas in reach, for the message.
                    own.push(frame.dirty_regions().map(|areas| {
                        let client = query_client_screen_rect(rig.glass.hwnd()).expect("client");
                        let size = (frame.width(), frame.height());
                        let mut near = areas.to_vec();
                        near.retain(|a| {
                            dirty_regions_intersect_window(
                                Some(std::slice::from_ref(a)),
                                client,
                                frame.monitor_rect(),
                                size,
                                DEFAULT_BLUR_HALO_PX,
                            )
                        });
                        near
                    }));
                }
                sleep(Duration::from_millis(8));
            }
        }
        if !own.is_empty() || rig.echoes.is_empty() {
            own.truncate(3);
            failed.push(format!(
                "{name}: {} echoes, drawn {own:?}",
                rig.echoes.len()
            ));
        }
    }
    assert!(failed.is_empty(), "{failed:#?}");
}

/// Changes racing our own presents: at rest the glass must have been drawn from what the screen
/// shows now.
#[test]
fn what_was_drawn_last_is_what_the_screen_shows_after_racing_changes() {
    let _screen = SCREEN.lock().unwrap_or_else(PoisonError::into_inner);
    keep_apartment();
    let Some(mut rig) = Rig::new() else {
        return;
    };
    assert!(rig.drawn_within(Duration::from_secs(5)), "no first frame");
    let mut rounds = 0;
    for gap in 0..40 {
        let (x, y) = PLACES[gap % PLACES.len()];
        // A burst at changing distances from the presents, ending in a known colour.
        for i in 0..3 {
            rig.change((150, 120 + 30 * i, 3));
            let wait = Instant::now() + Duration::from_millis((gap as u64 * 7) % 45);
            while Instant::now() < wait {
                rig.step();
            }
        }
        rig.change((x, y, 2));
        let color = rig.colors.wrapping_mul(0x003F_1F07) & 0x00FF_FFFF;
        rig.settle(&format!("gap {gap}"));
        let renderer = &rig.renderer;
        let frame = renderer.last_frame.as_ref().expect("frame");
        let behind = behind_window(
            renderer.last_window_rect.expect("drawn"),
            frame.monitor_rect(),
            (frame.width(), frame.height()),
        )
        .expect("on the monitor");
        let pixel = TextureRegion {
            x: (STILL.0 + x) as u32,
            y: (STILL.1 + y) as u32,
            width: 1,
            height: 1,
        };
        let bgra = renderer
            .capture
            .readback_texture_region(frame.texture(), pixel)
            .expect("readback");
        let [r, g, b, _] = color.to_le_bytes();
        assert_eq!(bgra[..3], [b, g, r], "gap {gap}: the capture is behind");
        let kept = renderer.same_pixels.as_ref().expect("comparison");
        // Retried: no answer in time reads as changed.
        assert!(
            (0..20).any(|_| kept.same(renderer.capture.context(), frame.texture(), behind)),
            "gap {gap}: a change at {x},{y} was never drawn"
        );
        rounds += 1;
    }
    assert_eq!(rounds, 40);
}
