//! Watches, calm glass and the grid between the units: changes that fall together with the
//! glass's own presents, calm under a solid pane, calm over scaled pictures, small changes.
#![allow(warnings, clippy::all)]

use std::sync::{Mutex, MutexGuard};
use std::thread::sleep;
use std::time::{Duration, Instant};

use vitrum::{
    BackdropArea, BackdropEventKind, BackdropImage, CalmParams, CaptureConfig, GlassOptions,
    GlassRenderer, Hwnd, LookParams, MonitorCapture, ScreenRect, ToneMode, Watch, WatchId,
    WatchRect,
};
use windows::Win32::Foundation::{COLORREF, HWND, RECT};
use windows::Win32::Graphics::Gdi::{
    CreateSolidBrush, DeleteObject, FillRect, GdiFlush, GetDC, ReleaseDC, ValidateRect,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, DispatchMessageW, MSG, PM_REMOVE, PeekMessageW,
    SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOZORDER, SetWindowPos, ShowWindow, WS_EX_NOACTIVATE,
    WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};
use windows::core::w;

const W: i32 = 120;
const H: i32 = 80;
const BLACK: u32 = 0;
const GREY: u32 = 0x0080_8080;
const WHITE: u32 = 0x00FF_FFFF;

/// The tests share one part of the screen, so they take turns.
static SCREEN: Mutex<()> = Mutex::new(());

fn screen() -> MutexGuard<'static, ()> {
    SCREEN.lock().unwrap_or_else(|broken| broken.into_inner())
}

fn pump() {
    let mut msg = MSG::default();
    // SAFETY: `msg` is a valid out-pointer for this thread's queue.
    while unsafe { PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE) }.as_bool() {
        // SAFETY: a message just taken from the queue.
        unsafe { DispatchMessageW(&msg) };
    }
}

struct Window(HWND);

impl Window {
    fn new(x: i32, y: i32, (width, height): (i32, i32), glass: bool) -> Self {
        let mut ex = WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST;
        if glass {
            ex |= WS_EX_NOREDIRECTIONBITMAP;
        }
        // SAFETY: the system `STATIC` class needs no registration.
        let hwnd = unsafe {
            CreateWindowExW(
                ex,
                w!("STATIC"),
                w!("vitrum-falsifier-pr34"),
                WS_POPUP,
                x,
                y,
                width,
                height,
                None,
                None,
                None,
                None,
            )
        }
        .expect("window");
        // SAFETY: the test's own window.
        let _ = unsafe { ShowWindow(hwnd, SW_SHOWNOACTIVATE) };
        pump();
        Self(hwnd)
    }

    fn hwnd(&self) -> Hwnd {
        Hwnd::new(self.0.0 as isize).expect("hwnd")
    }

    /// Fills `[left, top, right, bottom]` of the window with each colour in turn.
    fn paint(&self, parts: &[([i32; 4], u32)]) {
        pump();
        // SAFETY: the test's own window; the DC and the brushes are released before returning.
        unsafe {
            let dc = GetDC(Some(self.0));
            for &([left, top, right, bottom], colour) in parts {
                let brush = CreateSolidBrush(COLORREF(colour));
                let area = RECT {
                    left,
                    top,
                    right,
                    bottom,
                };
                FillRect(dc, &area, brush);
                let _ = DeleteObject(brush.into());
            }
            ReleaseDC(Some(self.0), dc);
            let _ = ValidateRect(Some(self.0), None);
            let _ = GdiFlush();
        }
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        // SAFETY: the test's own window.
        let _ = unsafe { DestroyWindow(self.0) };
    }
}

fn options(frost: f32) -> GlassOptions {
    GlassOptions {
        look: LookParams {
            frost,
            tint: 0.0,
            tint_color: None,
            refraction: 0.0,
            dispersion: 0.0,
            saturation: 1.0,
            rim_light: 0.0,
            grain: 0.0,
            tone: ToneMode::Dark,
            ..LookParams::default()
        },
        cursor_sheen: 0.0,
        ..GlassOptions::default()
    }
}

fn calm(seconds: f32, hold: bool) -> CalmParams {
    CalmParams { seconds, hold }
}

fn tick(r: &mut GlassRenderer) -> bool {
    sleep(Duration::from_millis(10));
    pump();
    r.render_frame(Some(Duration::from_millis(500)))
        .expect("frame")
}

/// Ticks until 25 in a row draw nothing; `false` if that does not happen in `limit`.
fn rests(r: &mut GlassRenderer, limit: Duration) -> bool {
    let until = Instant::now() + limit;
    let mut quiet = 0;
    while quiet < 25 {
        quiet = if tick(r) { 0 } else { quiet + 1 };
        if Instant::now() > until {
            return false;
        }
    }
    true
}

const LONG: Duration = Duration::from_secs(15);

// ---- A change that Windows reports as exactly the rectangle of the glass.

/// What an app hears of the backdrop through.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Ear {
    Watch,
    Calm,
    Grid,
}

/// The glass over windows that together cover exactly its rectangle.
struct Exact {
    backs: Vec<(Window, i32)>,
    glass: Window,
    r: GlassRenderer,
}

impl Exact {
    /// `pieces` windows side by side behind the glass at `x`.
    fn new(x: i32, pieces: i32) -> Self {
        let y = 200;
        let width = W / pieces;
        let backs: Vec<_> = (0..pieces)
            .map(|i| (Window::new(x + i * width, y, (width, H), false), width))
            .collect();
        for (back, width) in &backs {
            back.paint(&[([0, 0, *width, H], BLACK)]);
        }
        let glass = Window::new(x, y, (W, H), true);
        let r = GlassRenderer::attach(glass.hwnd(), CaptureConfig::default(), options(0.5))
            .expect("glass over the captured screen");
        Self { backs, glass, r }
    }

    fn fill(&self, colour: u32) {
        for (back, width) in &self.backs {
            back.paint(&[([0, 0, *width, H], colour)]);
        }
    }

    /// A tick of a glass that has a reason of its own to draw, such as a moving effect.
    fn busy_tick(&mut self) {
        self.r.backdrop_changed();
        tick(&mut self.r);
    }

    fn heard(&mut self, kind: BackdropEventKind) -> bool {
        self.r
            .take_backdrop_events()
            .iter()
            .any(|event| event.kind == kind)
    }

    /// Waits for the first `Still`, so that the next change is owed as a `Changed`.
    fn still(&mut self, busy: bool) -> bool {
        let until = Instant::now() + LONG;
        while Instant::now() < until {
            if busy {
                self.busy_tick();
            } else {
                tick(&mut self.r);
            }
            if self.heard(BackdropEventKind::Still) {
                return true;
            }
        }
        false
    }
}

/// Fills the backdrop with `colour` and tells whether `ear` learns of it.
fn learns(scene: &mut Exact, ear: Ear, busy: bool, colour: u32) -> bool {
    scene.fill(colour);
    if ear == Ear::Calm {
        // Only following the backdrop draws once the other reason is gone.
        for _ in 0..if busy { 30 } else { 0 } {
            scene.busy_tick();
        }
        let drawn = (0..80).filter(|_| tick(&mut scene.r)).count();
        return drawn >= 5;
    }
    let want = if colour == BLACK { 0.0 } else { 1.0 };
    let until = Instant::now() + Duration::from_secs(3);
    while Instant::now() < until {
        if busy {
            scene.busy_tick();
        } else {
            tick(&mut scene.r);
        }
        let seen = match ear {
            Ear::Watch => scene.heard(BackdropEventKind::Changed),
            Ear::Grid => scene
                .r
                .take_grid()
                .is_some_and(|grid| (grid.mean().luma - want).abs() < 0.05),
            Ear::Calm => unreachable!("handled above"),
        };
        if seen {
            return true;
        }
    }
    false
}

/// The changes, of three, that `ear` did not learn of.
fn missed(x: i32, pieces: i32, ear: Ear, busy: bool) -> Vec<usize> {
    let mut scene = Exact::new(x, pieces);
    match ear {
        Ear::Watch => {
            let watch = Watch::new(WatchRect::ALL, Duration::from_millis(150));
            assert!(scene.r.set_watch(WatchId(1), Some(watch)));
        }
        Ear::Calm => scene.r.set_calm(calm(if busy { 1.0 } else { 0.1 }, false)),
        Ear::Grid => scene.r.set_grid(true),
    }
    assert!(rests(&mut scene.r, LONG), "never rests before the change");
    let mut missed = Vec::new();
    for (round, colour) in [WHITE, BLACK, WHITE].into_iter().enumerate() {
        if ear == Ear::Watch {
            // Nothing is owed after a change that was not heard.
            if round == 0 || missed.is_empty() {
                assert!(scene.still(busy), "no Still before change {round}");
            }
        } else {
            assert!(rests(&mut scene.r, LONG), "never rests before {round}");
        }
        if busy {
            for _ in 0..10 {
                scene.busy_tick();
            }
        }
        if !learns(&mut scene, ear, busy, colour) {
            missed.push(round);
        }
    }
    missed
}

#[test]
fn a_change_of_exactly_the_glass_rectangle_reaches_a_watch_while_the_glass_draws() {
    let _turn = screen();
    let missed = missed(300, 1, Ear::Watch, true);
    assert!(missed.is_empty(), "changes never reported: {missed:?}");
}

#[test]
fn changes_that_look_like_our_own_present_reach_watch_calm_and_grid() {
    let _turn = screen();
    let mut wrong = Vec::new();
    let mut ran = 0;
    for ear in [Ear::Watch, Ear::Calm, Ear::Grid] {
        for busy in [false, true] {
            // In one piece, in pieces, and cut off by the edge of the screen.
            for (x, pieces) in [(300, 1), (300, 2), (-40, 1)] {
                let missed = missed(x, pieces, ear, busy);
                if !missed.is_empty() {
                    wrong.push(format!(
                        "{ear:?}, glass busy {busy}, {pieces} piece(s) at {x}: missed {missed:?}"
                    ));
                }
                ran += 1;
            }
        }
    }
    assert_eq!(ran, 18);
    assert!(
        wrong.is_empty(),
        "{} of {ran}:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}

/// A late answer of the graphics card may count as a change, so one quiet round of five is enough.
#[test]
fn keeps_our_own_presents_and_the_other_half_unheard() {
    let _turn = screen();
    let mut quiet = 0;
    let mut halves = 0;
    for round in 0..5 {
        let mut scene = Exact::new(300, 1);
        let half = |x| WatchRect {
            x,
            y: 0.0,
            width: W as f32 / 2.0,
            height: H as f32,
        };
        for (id, x) in [(1, 0.0), (2, W as f32 / 2.0)] {
            let watch = Watch::new(half(x), Duration::from_millis(150));
            assert!(scene.r.set_watch(WatchId(id), Some(watch)));
        }
        let mut still = [false; 2];
        for _ in 0..100 {
            scene.busy_tick();
            for event in scene.r.take_backdrop_events() {
                still[event.id.0 as usize - 1] |= event.kind == BackdropEventKind::Still;
            }
        }
        let mut changed = 0;
        for _ in 0..50 {
            scene.busy_tick();
            changed += scene
                .r
                .take_backdrop_events()
                .iter()
                .filter(|e| e.kind == BackdropEventKind::Changed)
                .count();
        }
        // Presents that count would hold `Still` back, or wake the watches.
        quiet += usize::from(still == [true; 2] && changed == 0);
        assert!(rests(&mut scene.r, LONG), "round {round}: never rests");
        scene.r.take_backdrop_events();
        // The whole window is drawn anew, and only its left half is another colour.
        scene.backs[0]
            .0
            .paint(&[([W / 2, 0, W, H], BLACK), ([0, 0, W / 2, H], WHITE)]);
        let mut right = 0;
        for _ in 0..50 {
            tick(&mut scene.r);
            right += scene
                .r
                .take_backdrop_events()
                .iter()
                .filter(|e| e.id == WatchId(2) && e.kind == BackdropEventKind::Changed)
                .count();
        }
        halves += usize::from(right == 0);
    }
    assert!(
        quiet > 0,
        "our own presents count as changes in every round"
    );
    assert!(halves > 0, "the resting half is reported in every round");
}

// ---- Changes smaller than `min_change_px`.

/// How often of three a change of `side` x `side` pixels wakes a watch that wants `min`, in a
/// backdrop window that is drawn anew as a whole.
fn woken(side: i32, min: u32, watched: WatchRect) -> usize {
    let margin = 40;
    let size = (W + 2 * margin, H + 2 * margin);
    let back = Window::new(300 - margin, 200 - margin, size, false);
    let whole = [0, 0, size.0, size.1];
    back.paint(&[(whole, GREY)]);
    let glass = Window::new(300, 200, (W, H), true);
    let mut r = GlassRenderer::attach(glass.hwnd(), CaptureConfig::default(), options(0.5))
        .expect("glass over the captured screen");
    let mut watch = Watch::new(watched, Duration::from_millis(100));
    watch.min_change_px = min;
    assert!(r.set_watch(WatchId(1), Some(watch)));
    let mut heard = 0;
    for round in 0..3 {
        // Long enough for the `Still` of 100 ms, and for the glass to rest.
        assert!(rests(&mut r, LONG), "never rests");
        r.take_backdrop_events();
        let (x, y) = (margin + 20, margin + 20);
        let spot = [x, y, x + side, y + side];
        let colour = if round % 2 == 0 { WHITE } else { GREY };
        back.paint(&[(whole, GREY), (spot, colour)]);
        let mut changed = false;
        for _ in 0..25 {
            tick(&mut r);
            changed |= r
                .take_backdrop_events()
                .iter()
                .any(|e| e.kind == BackdropEventKind::Changed);
        }
        heard += usize::from(changed);
    }
    heard
}

#[test]
fn four_changed_pixels_do_not_wake_a_watch_for_sixteen() {
    let _turn = screen();
    let heard = woken(2, 16, WatchRect::ALL);
    assert!(heard < 3, "woken by 4 pixels in {heard} of 3 rounds");
}

#[test]
fn min_change_px_counts_the_pixels_that_changed() {
    let _turn = screen();
    let part = WatchRect {
        x: 10.0,
        y: 10.0,
        width: 60.0,
        height: 50.0,
    };
    let mut wrong = Vec::new();
    let mut ran = 0;
    for watched in [WatchRect::ALL, part] {
        for (side, min) in [
            (1, 2),
            (3, 10),
            (3, 16),
            (9, 100),
            (1, 1),
            (4, 16),
            (20, 400),
        ] {
            let enough = side * side >= min;
            let heard = woken(side, min as u32, watched);
            // Too little must not wake it each time; enough must wake it every time.
            if (enough && heard < 3) || (!enough && heard == 3) {
                wrong.push(format!(
                    "{} changed px, wanted {min}, {watched:?}: woken {heard} of 3",
                    side * side
                ));
            }
            ran += 1;
        }
    }
    assert_eq!(ran, 14);
    assert!(
        wrong.is_empty(),
        "{} of {ran}:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}

// ---- Calm glass over a picture.

/// What the user sees of `glass` at these window pixels, as BGR.
fn seen<const N: usize>(glass: &Window, origin: (i32, i32), at: [(i32, i32); N]) -> [[u8; 3]; N] {
    let config = CaptureConfig {
        excluded_windows: Vec::new(),
        ..CaptureConfig::default()
    };
    // The last present may still be on its way to the screen.
    sleep(Duration::from_millis(100));
    let capture = MonitorCapture::start_for_window(Some(glass.hwnd()), config).expect("capture");
    let frame = capture.next_frame(Duration::from_secs(5)).expect("frame");
    at.map(|(x, y)| {
        let texel = ScreenRect::from_xywh(origin.0 + x, origin.1 + y, 1, 1);
        let (_, px) = capture.readback_screen_rect(&frame, texel).expect("read");
        [px[0], px[1], px[2]]
    })
}

fn near(a: [u8; 3], b: [u8; 3], most: u8) -> bool {
    a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= most)
}

fn flat(rgb: [u8; 3]) -> BackdropImage {
    let rgba: Vec<u8> = (0..64 * 64)
        .flat_map(|_| [rgb[0], rgb[1], rgb[2], 255])
        .collect();
    BackdropImage::from_rgba(64, 64, &rgba).expect("picture")
}

/// Calm glass that is on its way from a black to a white picture.
fn on_the_way(frost: f32) -> (Window, GlassRenderer) {
    let glass = Window::new(300, 200, (W, H), true);
    let mut r = GlassRenderer::attach_image(
        glass.hwnd(),
        &flat([0; 3]),
        BackdropArea::Window,
        options(frost),
    )
    .expect("glass over a picture");
    r.set_calm(calm(0.1, false));
    assert!(rests(&mut r, LONG), "never rests over the first picture");
    r.set_backdrop_image(&flat([255; 3]), BackdropArea::Window)
        .expect("new picture");
    for _ in 0..4 {
        tick(&mut r);
    }
    (glass, r)
}

const MIDDLE: [(i32, i32); 1] = [(W / 2, H / 2)];

#[test]
fn a_solid_pane_rests_when_it_comes_while_calm_follows() {
    let _turn = screen();
    let (_glass, mut r) = on_the_way(0.5);
    r.set_solid_backdrop(Some([0.2, 0.4, 0.6]));
    assert!(
        rests(&mut r, Duration::from_secs(5)),
        "the solid pane is drawn again in every tick"
    );
}

#[test]
fn every_solid_pane_over_calm_glass_shows_its_colour_rests_and_gives_the_picture_back() {
    let _turn = screen();
    let mut wrong = Vec::new();
    let mut ran = 0;
    for frost in [0.0, 0.5] {
        for with in ["following", "hold in the same tick", "slower", "settled"] {
            let case = format!("frost {frost}, {with}");
            let (glass, mut r) = on_the_way(frost);
            match with {
                "hold in the same tick" => r.set_calm(calm(0.1, true)),
                "slower" => r.set_calm(calm(30.0, false)),
                "settled" => assert!(rests(&mut r, LONG), "{case}: never settled"),
                _ => {}
            }
            r.set_solid_backdrop(Some([0.2, 0.4, 0.6]));
            if !rests(&mut r, Duration::from_secs(5)) {
                wrong.push(format!("{case}: the solid pane never rests"));
            }
            let [pane] = seen(&glass, (300, 200), MIDDLE);
            if !near(pane, [153, 102, 51], 3) {
                wrong.push(format!("{case}: the solid pane shows BGR {pane:?}"));
            }
            // A picture that comes under the pane is there once the pane goes.
            r.set_backdrop_image(&flat([255, 0, 0]), BackdropArea::Window)
                .expect("red picture");
            for _ in 0..5 {
                tick(&mut r);
            }
            r.set_solid_backdrop(None);
            if !rests(&mut r, Duration::from_secs(5)) {
                wrong.push(format!("{case}: never rests after the pane"));
            }
            let [after] = seen(&glass, (300, 200), MIDDLE);
            if !(after[2] > 200 && after[0] < 60 && after[1] < 60) {
                wrong.push(format!("{case}: after the pane BGR {after:?}, not red"));
            }
            ran += 1;
        }
    }
    assert_eq!(ran, 8);
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The screen rectangle under the picture: 12 x 8 blocks of 50 pixels, each of its own colour.
const AREA: (i32, i32) = (60, 60);

/// The blocks as a picture of `side` texels per block.
fn blocks(side: usize) -> BackdropImage {
    let (w, h) = (12 * side, 8 * side);
    let rgba: Vec<u8> = (0..w * h)
        .flat_map(|i| {
            let (col, row) = (i % w / side, i / w / side);
            [
                20 + col as u8 * 20,
                20 + row as u8 * 30,
                if (col + row) % 2 == 0 { 30 } else { 220 },
                255,
            ]
        })
        .collect();
    BackdropImage::from_rgba(w as u32, h as u32, &rgba).expect("picture")
}

/// Points of the window at least 5 pixels from a block's edge in every case below. Over the
/// edges of the picture they show whether it ends there or is stretched.
const POINTS: [(i32, i32); 4] = [(35, 25), (95, 25), (35, 65), (95, 65)];

/// The glass over the blocks at rest.
fn over_blocks(
    side: usize,
    area: BackdropArea,
    at: (i32, i32),
    params: CalmParams,
) -> Result<[[u8; 3]; 4], String> {
    let glass = Window::new(at.0, at.1, (W, H), true);
    let mut r = GlassRenderer::attach_image(glass.hwnd(), &blocks(side), area, options(0.0))
        .expect("glass over a picture");
    r.set_calm(params);
    let until = Instant::now() + LONG;
    let mut quiet = 0;
    while quiet < 25 {
        sleep(Duration::from_millis(10));
        pump();
        let drawn = r
            .render_frame(None)
            .map_err(|err| format!("no glass: {err:?}"))?;
        quiet = if drawn { 0 } else { quiet + 1 };
        if Instant::now() > until {
            return Err("never rests".into());
        }
    }
    if params.hold {
        // Held glass keeps its picture, also when another one of the same size comes.
        let white = vec![255; 12 * side * 8 * side * 4];
        let other = BackdropImage::from_rgba(12 * side as u32, 8 * side as u32, &white);
        r.set_backdrop_image(&other.expect("picture"), area)
            .expect("new picture");
        for _ in 0..10 {
            tick(&mut r);
        }
    }
    Ok(seen(&glass, at, POINTS))
}

/// What is wrong with calm glass against the live one.
fn unlike(live: [[u8; 3]; 4], calm: Result<[[u8; 3]; 4], String>) -> Option<String> {
    match calm {
        Ok(calm) if live.iter().zip(calm).all(|(l, c)| near(*l, c, 4)) => None,
        calm => Some(format!("BGR live {live:?}, calm {calm:?}")),
    }
}

#[test]
fn calm_clear_glass_shows_the_part_of_a_scaled_picture_behind_it() {
    let _turn = screen();
    let area = BackdropArea::Screen(ScreenRect::from_xywh(AREA.0, AREA.1, 600, 400));
    let at = (AREA.0 + 240, AREA.1 + 160);
    let live = over_blocks(100, area, at, CalmParams::default()).expect("live glass");
    let calm = over_blocks(100, area, at, calm(0.1, false));
    assert_eq!(unlike(live, calm), None);
}

#[test]
fn calm_clear_glass_rests_at_the_live_picture_at_any_scale_and_place() {
    let _turn = screen();
    let area = BackdropArea::Screen(ScreenRect::from_xywh(AREA.0, AREA.1, 600, 400));
    let mut wrong = Vec::new();
    let mut ran = 0;
    for side in [50, 100, 25] {
        for (name, area, dx, dy) in [
            ("inside", area, 240, 160),
            ("top left", area, 40, 60),
            ("over the left edge", area, -50, 160),
            ("over the corner", area, 526, 360),
            ("covering the window", BackdropArea::Window, 240, 160),
        ] {
            let at = (AREA.0 + dx, AREA.1 + dy);
            let live = over_blocks(side, area, at, CalmParams::default()).expect("live glass");
            for params in [calm(0.1, false), calm(0.0, true)] {
                if let Some(what) = unlike(live, over_blocks(side, area, at, params)) {
                    wrong.push(format!(
                        "{side} texels for 50 px, {name}, {params:?}: {what}"
                    ));
                }
                ran += 1;
            }
        }
    }
    assert_eq!(ran, 30);
    assert!(
        wrong.is_empty(),
        "{} of {ran}:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}
