//! A full frame pool drops frames with their changed areas. A list after such a drain must
//! not be trusted, and culling must stay on while the pool has room.

use std::io::Write;
use std::thread::sleep;

use windows::Win32::Foundation::{COLORREF, RECT};
use windows::Win32::Graphics::Gdi::{
    CreateSolidBrush, DeleteObject, FillRect, GdiFlush, GetDC, ReleaseDC,
};
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, DispatchMessageW, MSG, PM_REMOVE, PeekMessageW,
    SW_SHOWNOACTIVATE, ShowWindow, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};
use windows_core::w;

use super::*;
use crate::dirty::dirty_regions_intersect_window;

const ROUNDS: usize = 20;
/// Side of a painted square.
const SIDE: i32 = 20;
/// Top left of the window the test paints in, on the primary monitor.
const ORIGIN: i32 = 80;

fn region(x: u32) -> TextureRegion {
    TextureRegion {
        x,
        y: 0,
        width: 10,
        height: 10,
    }
}

#[test]
fn list_is_dropped_once_the_pool_may_have_been_full() {
    let lists = [
        None,
        Some(vec![]),
        Some(vec![region(0)]),
        Some(vec![region(500), region(0)]),
    ];
    let cases = [
        (0, true),
        (1, true),
        (2, false),
        (3, false),
        (4, false),
        (5, false),
        (usize::MAX, false),
    ];
    for taken in (2..10_000).chain([usize::MAX - 1, usize::MAX]) {
        assert_eq!(list_after_drain(taken, Some(vec![])), None, "taken {taken}");
    }
    assert_eq!(POOL_SIZE, 3);
    for (taken, kept) in cases {
        for list in &lists {
            let expected = list.clone().filter(|_| kept);
            let got = list_after_drain(taken, list.clone());
            assert_eq!(got, expected, "taken {taken}, {list:?}");
        }
    }
}

#[test]
fn a_possible_drop_redraws_a_window_with_no_listed_change_behind_it() {
    let monitor = ScreenRect::from_xywh(0, 0, 1920, 1080);
    let window = ScreenRect::from_xywh(0, 0, 100, 100);
    for (taken, redraw) in [(0, false), (1, false), (2, true), (7, true)] {
        for list in [Some(vec![]), Some(vec![region(500)])] {
            let after = list_after_drain(taken, list);
            let hit =
                dirty_regions_intersect_window(after.as_deref(), window, monitor, (1920, 1080), 0);
            assert_eq!(hit, redraw, "taken {taken}");
        }
    }
}

/// A topmost popup that is painted directly, destroyed on drop.
struct Canvas {
    hwnd: HWND,
    paints: u32,
}

impl Canvas {
    fn show() -> Self {
        // SAFETY: A system window class; the thread is made DPI aware for physical pixels.
        unsafe {
            SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let hwnd = CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                w!("STATIC"),
                None,
                WS_POPUP,
                ORIGIN,
                ORIGIN,
                640,
                60,
                None,
                None,
                None,
                None,
            )
            .expect("create test window");
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            Self { hwnd, paints: 0 }
        }
    }

    /// Paints square `slot` in a colour it did not have before, then waits `wait` ms.
    fn paint(&mut self, slot: i32, wait: u64) {
        self.paints += 1;
        let color = self.paints.wrapping_mul(0x003F_1F07) & 0x00FF_FFFF;
        let left = SIDE + slot * 100;
        let rect = RECT {
            left,
            top: SIDE,
            right: left + SIDE,
            bottom: 2 * SIDE,
        };
        let mut msg = MSG::default();
        // SAFETY: Our own window, its DC and a brush, all released here.
        unsafe {
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&msg);
            }
            let dc = GetDC(Some(self.hwnd));
            let brush = CreateSolidBrush(COLORREF(color));
            FillRect(dc, &rect, brush);
            let _ = DeleteObject(brush.into());
            ReleaseDC(Some(self.hwnd), dc);
            let _ = GdiFlush();
        }
        sleep(Duration::from_millis(wait));
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        // SAFETY: Owned window of this thread.
        let _ = unsafe { DestroyWindow(self.hwnd) };
    }
}

/// Whether every pixel of square `slot` is in a listed area.
fn listed(list: &[TextureRegion], monitor: ScreenRect, slot: i32) -> bool {
    let left = (ORIGIN + SIDE + slot * 100 - monitor.left) as u32;
    let top = (ORIGIN + SIDE - monitor.top) as u32;
    (left..left + SIDE as u32).all(|x| {
        (top..top + SIDE as u32).all(|y| {
            list.iter()
                .any(|r| x >= r.x && x - r.x < r.width && y >= r.y && y - r.y < r.height)
        })
    })
}

fn skip(why: &str) {
    // Written to the handle itself, which the test harness does not capture.
    let _ = writeln!(std::io::stderr(), "SKIPPED selfcheck_full_pool: {why}");
}

/// Paints `paints` squares, draining after those whose bit is set in `drain_after`. Every paint
/// must be in a later frame's list, or a frame without a list must follow it. The caller keeps the
/// newest frame if `holds`, as the renderer does. `first` starts the drains with `next_frame`.
fn no_paint_is_lost(
    capture: &MonitorCapture,
    canvas: &mut Canvas,
    (holds, first): (bool, bool),
    (paints, drain_after, gap): (i32, u32, u64),
) {
    let case = format!(
        "holds {holds}, next_frame {first}, {paints} paints, drains {drain_after:#b}, gap {gap}"
    );
    let monitor = capture.monitor_rect();
    let take = || capture.try_latest_frame().expect("drain");
    let mut held = take().filter(|_| holds);
    let mut unseen = Vec::new();
    let see = |frame: &CapturedFrame, unseen: &mut Vec<i32>| match frame.dirty_regions() {
        None => unseen.clear(),
        Some(list) => unseen.retain(|&slot| !listed(list, monitor, slot)),
    };
    for slot in 0..paints {
        canvas.paint(slot, gap);
        unseen.push(slot);
        if drain_after & (1 << slot) != 0
            && let Some(frame) = take()
        {
            see(&frame, &mut unseen);
            held = holds.then_some(frame);
        }
    }
    if first {
        let frame = capture.next_frame(Duration::from_secs(2)).expect(&case);
        see(&frame, &mut unseen);
        held = holds.then_some(frame);
    }
    let deadline = Instant::now() + Duration::from_secs(2);
    while !unseen.is_empty() && Instant::now() < deadline {
        if let Some(frame) = take() {
            see(&frame, &mut unseen);
            held = holds.then_some(frame);
        }
        sleep(Duration::from_millis(2));
    }
    assert!(unseen.is_empty(), "{case}: paints {unseen:?} are lost");
    drop(held);
}

/// One test, so that the two cases never paint over each other.
#[test]
fn a_real_capture_loses_no_paint_without_saying_so() {
    let mut canvas = Canvas::show();
    let hwnd = Hwnd::new(canvas.hwnd.0 as isize).expect("non-null HWND");
    let config = CaptureConfig::default();
    let capture = match MonitorCapture::start_for_window(Some(hwnd), config) {
        Ok(capture) => capture,
        Err(err) => return skip(&format!("no screen capture: {err}")),
    };
    let monitor = capture.monitor_rect();
    canvas.paint(0, 100);
    // `next_frame` passes Windows' own list through, so it shows whether there is one.
    let mut held = match capture.next_frame(Duration::from_secs(5)) {
        Ok(frame) => frame,
        Err(err) => return skip(&format!("no captured frame: {err}")),
    };
    // Asked of Windows itself: a fault in our own reading of the list must not skip the test.
    let areas = held
        ._frame
        .as_ref()
        .expect("a captured frame")
        .DirtyRegions();
    if areas.is_err() {
        return skip("this Windows reports no changed areas");
    }
    let take = || capture.try_latest_frame().expect("drain");

    for round in 0..ROUNDS {
        // Start from an empty queue, holding the newest frame.
        if let Some(frame) = take() {
            drop(std::mem::replace(&mut held, frame));
        }
        for slot in 0..4 {
            canvas.paint(slot, 70);
        }
        let latest = take().expect("a frame after four paints");
        if let Some(list) = latest.dirty_regions() {
            for slot in 0..4 {
                assert!(
                    listed(list, monitor, slot),
                    "round {round}: paint {slot} is missing from {list:?}"
                );
            }
        }
        held = latest;
    }

    let mut with_list = 0;
    for _ in 0..ROUNDS {
        if let Some(frame) = take() {
            held = frame;
        }
        canvas.paint(0, 0);
        let deadline = Instant::now() + Duration::from_secs(2);
        while Instant::now() < deadline {
            if let Some(frame) = take() {
                held = frame;
                match held.dirty_regions() {
                    None => break,
                    Some(list) if listed(list, monitor, 0) => {
                        with_list += 1;
                        break;
                    }
                    Some(_) => {}
                }
            }
            sleep(Duration::from_millis(2));
        }
    }
    assert!(
        with_list > ROUNDS / 2,
        "only {with_list} of {ROUNDS} paints were listed with room in the pool"
    );
    drop(held);

    let mut cases = 0;
    for gap in [4, 25, 70] {
        for paints in [1, 2, 3, 4, 6] {
            for holds in [false, true] {
                for drain_after in [0, 0b1, 0b10, 0b1_0101, 0b11_1111] {
                    let mode = (holds, false);
                    no_paint_is_lost(&capture, &mut canvas, mode, (paints, drain_after, gap));
                    cases += 1;
                }
                no_paint_is_lost(&capture, &mut canvas, (holds, true), (paints, 0, gap));
                cases += 1;
            }
        }
    }
    assert_eq!(cases, 3 * 5 * 2 * 6);
}
