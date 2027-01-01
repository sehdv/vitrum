//! Watches, calm glass and the brightness grid over a moving and a resting backdrop.
//!
//! `cargo run --example m15_sense` paints coloured bars whose left half moves for 4 s and
//! rests for 4 s, with a glass window over them that watches both halves. Keys: C turns
//! calm on and off, H holds and releases, Esc ends. `--still` never moves the bars,
//! `--calm` starts calm, `--seconds N` ends the run.

use std::sync::atomic::{AtomicI32, Ordering};
use std::time::{Duration, Instant};

use vitrum::{
    BackdropEventKind, BackdropGrid, CalmParams, GlassEngine, GlassOptions, GlassShape, Hwnd,
    LensSpec, Watch, WatchId, WatchRect,
};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateSolidBrush, DeleteObject, EndPaint, FillRect, InvalidateRect, PAINTSTRUCT,
    UpdateWindow,
};
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

const BACK_CLASS: PCWSTR = w!("VitrumM15Bars");
const GLASS_CLASS: PCWSTR = w!("VitrumM15Glass");
const BACK: (i32, i32) = (900, 600);
const GLASS: (i32, i32) = (640, 400);
const LABEL: (f32, f32) = (160.0, 40.0);
/// The label in window fractions.
const LABEL_SIZE: [f32; 2] = [LABEL.0 / GLASS.0 as f32, LABEL.1 / GLASS.1 as f32];
const NAMES: [&str; 2] = ["left", "right"];
const BAR: i32 = 60;
/// One step of the moving bars, about 30 a second.
const STEP: Duration = Duration::from_millis(33);
/// The bars move for this long, then rest for this long.
const PHASE: Duration = Duration::from_secs(4);
/// Frames drawn this soon after a stop still belong to the movement.
const LATE: Duration = Duration::from_millis(500);
/// Longer than the 100 ms between two reads of the grid, so a `Still` finds a fresh one.
const STILL_AFTER: Duration = Duration::from_millis(500);
const CALM_SECONDS: f32 = 2.0;

/// How far the left half of the bars has moved, in pixels.
static SHIFT: AtomicI32 = AtomicI32::new(0);

/// The full height of the backdrop between `left` and `right`.
fn column(left: i32, right: i32) -> RECT {
    RECT {
        left,
        top: 0,
        right,
        bottom: BACK.1,
    }
}

/// Upright bars over the backdrop window; only those left of the middle are shifted.
fn paint(window: HWND) {
    // 0x00BBGGRR.
    let colors = [
        0x0030_30D0,
        0x0030_C0E0,
        0x0040_A040,
        0x00C0_6030,
        0x00E0_E0E0,
    ];
    let mut info = PAINTSTRUCT::default();
    // SAFETY: called for WM_PAINT of this window; ended below.
    let dc = unsafe { BeginPaint(window, &mut info) };
    let period = BAR * colors.len() as i32;
    for (half, shift) in [(0, SHIFT.load(Ordering::Relaxed)), (1, 0)] {
        let (left, right) = (half * BACK.0 / 2, (half + 1) * BACK.0 / 2);
        for bar in (left - period) / BAR..right / BAR + 1 {
            let x = bar * BAR + shift % period;
            let rect = column(x.max(left), (x + BAR).min(right));
            if rect.left < rect.right {
                let color = colors[bar.rem_euclid(colors.len() as i32) as usize];
                // SAFETY: a brush made, used and deleted here, on the DC of this paint.
                unsafe {
                    let brush = CreateSolidBrush(COLORREF(color));
                    FillRect(dc, &rect, brush);
                    let _ = DeleteObject(brush.into());
                }
            }
        }
    }
    // SAFETY: ends the paint begun above.
    let _ = unsafe { EndPaint(window, &info) };
}

extern "system" fn backdrop_procedure(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if message == WM_PAINT {
        paint(window);
        return LRESULT(0);
    }
    procedure(window, message, w, l)
}

extern "system" fn procedure(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if message == WM_DESTROY {
        // SAFETY: ends the message loop of this thread.
        unsafe { PostQuitMessage(0) };
        return LRESULT(0);
    }
    // SAFETY: forwards the arguments Windows gave this procedure.
    unsafe { DefWindowProcW(window, message, w, l) }
}

/// A shown popup window; an owned one stays above its owner.
fn create_window(
    class: PCWSTR,
    (x, y): (i32, i32),
    (width, height): (i32, i32),
    owner: Option<HWND>,
) -> windows::core::Result<HWND> {
    // SAFETY: a class registered by `main`, with no pointers passed.
    unsafe {
        let window = CreateWindowExW(
            Default::default(),
            class,
            w!("Vitrum watches"),
            WS_POPUP,
            x,
            y,
            width,
            height,
            owner,
            None,
            None,
            None,
        )?;
        let _ = ShowWindow(window, SW_SHOW);
        let _ = UpdateWindow(window);
        Ok(window)
    }
}

/// The ink for the top row and the calmest place for the label, as text.
fn describe(grid: Option<&BackdropGrid>) -> String {
    let Some(grid) = grid else {
        return "grid none yet".to_string();
    };
    let ink = grid.ink([0.0, 0.0, 1.0, 1.0 / BackdropGrid::ROWS as f32]);
    let [x, y, ..] = grid.calmest(LABEL_SIZE);
    let name = if ink.color[0] > 0.5 { "white" } else { "black" };
    format!(
        "top row ink {name} ({:.1}:1), calmest label spot {:.0},{:.0} px",
        ink.contrast,
        x * GLASS.0 as f32,
        y * GLASS.1 as f32
    )
}

fn usage() -> ! {
    eprintln!("usage: m15_sense [--still] [--calm] [--seconds N]");
    std::process::exit(2);
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    env_logger::init();
    let (mut still, mut limit) = (false, None);
    let mut calm = CalmParams::default();
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--still" => still = true,
            "--calm" => calm.seconds = CALM_SECONDS,
            "--seconds" => {
                let n = args.next().and_then(|n| n.parse().ok());
                limit = Some(Duration::from_secs(n.unwrap_or_else(|| usage())));
            }
            _ => usage(),
        }
    }

    // SAFETY: the class names and procedures live as long as the program.
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let mut class = WNDCLASSW {
            lpfnWndProc: Some(backdrop_procedure),
            lpszClassName: BACK_CLASS,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            ..Default::default()
        };
        RegisterClassW(&class);
        class.lpfnWndProc = Some(procedure);
        class.lpszClassName = GLASS_CLASS;
        // Dark, to suit the glass where no frame covers it yet.
        class.hbrBackground = CreateSolidBrush(COLORREF(0x002C_2220));
        RegisterClassW(&class);
    }
    let backdrop = create_window(BACK_CLASS, (200, 150), BACK, None)?;
    // In the middle, so that the halves of the glass lie over the halves of the bars.
    let place = (200 + (BACK.0 - GLASS.0) / 2, 150 + (BACK.1 - GLASS.1) / 2);
    let window = create_window(GLASS_CLASS, place, GLASS, Some(backdrop))?;
    let hwnd = Hwnd(window.0 as isize);

    let engine = GlassEngine::default();
    // A square pane fills the window.
    let options = GlassOptions {
        shape: GlassShape::FullWindow {
            corner_radius_px: 0.0,
            corner_style: Default::default(),
        },
        ..Default::default()
    };
    // Attached first: the engine ignores these settings for a window it does not know.
    engine.attach(hwnd, options);
    let half = GLASS.0 as f32 / 2.0;
    for (id, x) in [(1, 0.0), (2, half)] {
        let rect = WatchRect {
            x,
            y: 0.0,
            width: half,
            height: GLASS.1 as f32,
        };
        engine.set_watch(hwnd, WatchId(id), Some(Watch::new(rect, STILL_AFTER)));
    }
    engine.set_grid(hwnd, true);
    engine.set_calm(hwnd, calm);

    let started = Instant::now();
    let (mut stepped, mut reported) = (started, started);
    // Per watch, and per [moving, resting].
    let (mut events, mut frames, mut seen) = ([0u32; 2], [0u64; 2], 0u64);
    // A `Still` came and the label has not moved yet.
    let mut place_label = false;
    'run: while limit.is_none_or(|limit| started.elapsed() < limit) {
        let mut message = MSG::default();
        // SAFETY: pumps the messages of this thread.
        while unsafe { PeekMessageW(&mut message, None, 0, 0, PM_REMOVE) }.as_bool() {
            if message.message == WM_QUIT {
                break 'run;
            }
            if message.message == WM_KEYDOWN {
                match message.wParam.0 as u8 {
                    0x1B => break 'run,
                    b'C' => calm.seconds = CALM_SECONDS - calm.seconds,
                    b'H' => calm.hold = !calm.hold,
                    _ => {}
                }
                engine.set_calm(hwnd, calm);
            }
            // SAFETY: a message just taken from the queue.
            unsafe { DispatchMessageW(&message) };
        }

        let elapsed = started.elapsed();
        let in_cycle = Duration::from_nanos((elapsed.as_nanos() % (2 * PHASE).as_nanos()) as u64);
        let moving = !still && in_cycle < PHASE;
        if moving && stepped.elapsed() >= STEP {
            stepped = Instant::now();
            SHIFT.fetch_add(4, Ordering::Relaxed);
            let left = column(0, BACK.0 / 2);
            // SAFETY: a window of this thread and a live local.
            let _ = unsafe { InvalidateRect(Some(backdrop), Some(&left), false) };
        }

        // The first half second after each stop counts as moving, so that late frames do
        // not blur what was drawn at rest.
        let resting = still || in_cycle >= PHASE + LATE;
        let drawn = engine.metrics().frames_rendered;
        frames[usize::from(resting)] += drawn - seen;
        seen = drawn;

        for event in engine.take_backdrop_events(hwnd) {
            let at = (event.id.0 - 1) as usize;
            events[at] += 1;
            let (time, name) = (elapsed.as_secs_f32(), NAMES[at]);
            println!("{time:7.2} s  {name}  {:?}", event.kind);
            place_label |= event.kind == BackdropEventKind::Still;
        }
        if place_label && let Some(grid) = engine.backdrop_grid(hwnd) {
            let [x, y, ..] = grid.calmest(LABEL_SIZE);
            let (x, y) = (x * GLASS.0 as f32, y * GLASS.1 as f32);
            engine.set_lens(hwnd, 0, Some(LensSpec::capsule(x, y, LABEL.0, LABEL.1)));
            place_label = false;
        }
        if reported.elapsed() >= Duration::from_secs(1) {
            reported = Instant::now();
            let text = describe(engine.backdrop_grid(hwnd).as_ref());
            println!("{:7.2} s  frames {drawn}, {text}", elapsed.as_secs_f32());
        }
        std::thread::sleep(Duration::from_millis(16));
    }

    let ([left, right], [moved, rested]) = (events, frames);
    println!("events: left {left}, right {right}; frames: {moved} while moving, {rested} at rest");
    // Hidden first: a detached window would stay on screen bare. The owned glass goes too.
    // SAFETY: windows of this thread; a closed one is refused.
    unsafe {
        let _ = ShowWindow(window, SW_HIDE);
        let _ = ShowWindow(backdrop, SW_HIDE);
    }
    engine.detach(hwnd);
    Ok(())
}
