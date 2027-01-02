//! Calm glass in the renderer: when it is due, when its history is dropped, and what it
//! shows on a window.

use std::time::{Duration, Instant};

use windows::Win32::Foundation::{COLORREF, HWND, RECT};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BUFFER_DESC, D3D11_CPU_ACCESS_READ, D3D11_MAP_READ, D3D11_MAPPED_SUBRESOURCE,
    D3D11_TEXTURE2D_DESC, D3D11_USAGE_STAGING, ID3D11Texture2D,
};
use windows::Win32::Graphics::Gdi::{
    CreateSolidBrush, DeleteObject, FillRect, GdiFlush, GetDC, ReleaseDC, ValidateRect,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, DispatchMessageW, MSG, PM_REMOVE, PeekMessageW,
    SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOZORDER, SetWindowPos, ShowWindow, WS_EX_NOACTIVATE,
    WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};
use windows::core::Interface;

use super::{GlassOptions, GlassRenderer};
use crate::backdrop_feed::{CalmState, Echo};
use crate::calm::CalmParams;
use crate::dirty::{DEFAULT_BLUR_HALO_PX, dirty_regions_intersect_window};
use crate::look::LookParams;
use crate::types::{CaptureConfig, Hwnd, ScreenRect, TextureRegion};

fn calm(seconds: f32, hold: bool) -> CalmParams {
    CalmParams { seconds, hold }
}

fn screen(x: i32, y: i32, width: i32, height: i32) -> ScreenRect {
    ScreenRect::from_xywh(x, y, width, height)
}

const fn region(x: u32, y: u32, width: u32, height: u32) -> TextureRegion {
    TextureRegion {
        x,
        y,
        width,
        height,
    }
}

#[test]
fn only_new_values_count_and_off_forgets_everything() {
    let mut state = CalmState::default();
    #[rustfmt::skip]
    let steps = [
        (calm(0.0, false), false),
        (calm(0.5, false), true),
        (calm(0.5, false), false),
        (calm(0.5, true), true),
        (calm(f32::NAN, false), true),
        (calm(f32::NAN, false), false),
        (calm(1.0, false), true),
    ];
    for (params, new) in steps {
        assert_eq!(state.set(params), new, "{params:?}");
    }
    let now = Instant::now();
    let place = (
        screen(0, 0, 10, 10),
        screen(0, 0, 100, 100),
        (100, 100),
        true,
    );
    state.moved(place);
    state.dt(now, false);
    state.presented(place.0);
    assert!(state.echo.is_some());
    assert!(state.set(calm(0.0, false)));
    assert!(state.place.is_none() && state.last_run.is_none() && state.echo.is_none());
    state.presented(place.0);
    assert!(state.echo.is_none(), "off remembers no present");
}

#[test]
fn the_history_is_dropped_when_its_place_changes() {
    let base = (
        screen(10, 10, 50, 40),
        screen(0, 0, 100, 100),
        (100, 100),
        true,
    );
    let mut state = CalmState::default();
    assert!(state.moved(base), "no history yet");
    assert!(!state.moved(base));
    let others = [
        (screen(11, 10, 50, 40), base.1, base.2, base.3),
        (screen(10, 10, 51, 40), base.1, base.2, base.3),
        (base.0, screen(-100, 0, 100, 100), base.2, base.3),
        (base.0, base.1, (200, 100), base.3),
        (base.0, base.1, base.2, false),
    ];
    for other in others {
        assert!(state.moved(other), "{other:?}");
        assert!(!state.moved(other), "{other:?}");
        assert!(state.moved(base), "back from {other:?}");
    }
}

#[test]
fn time_counts_only_while_settling() {
    let mut state = CalmState::default();
    let start = Instant::now();
    let at = |ms| start + Duration::from_millis(ms);
    for (ms, settling, dt) in [
        (0, false, 0.0),
        (20, true, 0.02),
        (270, true, 0.25),
        (60_270, false, 0.0),
        (60_300, true, 0.03),
        (70_300, true, 10.0),
    ] {
        let got = state.dt(at(ms), settling);
        assert!((got - dt).abs() < 1e-4, "{ms}: {got}");
    }
    assert_eq!(CalmState::default().dt(start, true), 0.0, "first run");
}

#[test]
fn only_a_real_change_near_the_window_counts() {
    let monitor = screen(-1000, 0, 1000, 800);
    let window = screen(-800, 100, 200, 100);
    let glass = region(200, 100, 200, 100);
    let size = (1000, 800);
    #[rustfmt::skip]
    let cases: &[(Option<&[TextureRegion]>, bool)] = &[
        (None, true),
        (Some(&[]), false),
        (Some(&[glass]), false),
        (Some(&[region(200, 100, 200, 50), region(200, 150, 200, 50)]), false),
        (Some(&[glass, region(250, 120, 10, 10)]), true),
        (Some(&[region(250, 120, 10, 10)]), true),
        // Within 32 px of each side, and just beyond.
        (Some(&[region(160, 120, 9, 9)]), true),
        (Some(&[region(160, 120, 8, 9)]), false),
        (Some(&[region(431, 120, 9, 9)]), true),
        (Some(&[region(432, 120, 9, 9)]), false),
        (Some(&[region(250, 60, 9, 9)]), true),
        (Some(&[region(250, 60, 9, 8)]), false),
        (Some(&[region(250, 231, 9, 9)]), true),
        (Some(&[region(250, 232, 9, 9)]), false),
        (Some(&[region(700, 600, 50, 50)]), false),
    ];
    for &(dirty, real) in cases {
        let mut state = CalmState::default();
        state.set(calm(1.0, false));
        state.presented(window);
        assert_eq!(
            state.changed(dirty, window, monitor, size),
            real,
            "{dirty:?}"
        );
    }
    // The echo comes at most twice; after that the same area is a change.
    let mut state = CalmState::default();
    state.set(calm(1.0, false));
    state.echo = Some(Echo::of(window, None));
    for real in [false, false, true] {
        assert_eq!(state.changed(Some(&[glass]), window, monitor, size), real);
    }
}

struct Window(HWND);

impl Window {
    fn new(x: i32, y: i32, (width, height): (i32, i32), glass: bool) -> Self {
        let mut ex = WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST;
        if glass {
            ex |= WS_EX_NOREDIRECTIONBITMAP;
        }
        // SAFETY: The system `STATIC` class needs no registration; no handle is passed in.
        let hwnd = unsafe {
            CreateWindowExW(
                ex,
                windows_core::w!("STATIC"),
                windows_core::w!("vitrum-calm"),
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
        .expect("create test HWND");
        // SAFETY: Owned window, shown without activating.
        let _ = unsafe { ShowWindow(hwnd, SW_SHOWNOACTIVATE) };
        pump();
        Self(hwnd)
    }

    /// Fills the window: `left` up to `split`, `right` from there.
    fn paint(&self, split: i32, left: u32, right: u32) {
        pump();
        // SAFETY: Owned window; the DC and brushes are released before returning.
        unsafe {
            let dc = GetDC(Some(self.0));
            for (from, to, colour) in [(0, split, left), (split, 1000, right)] {
                let brush = CreateSolidBrush(COLORREF(colour));
                let area = RECT {
                    left: from,
                    top: 0,
                    right: to,
                    bottom: 1000,
                };
                FillRect(dc, &area, brush);
                let _ = DeleteObject(brush.into());
            }
            ReleaseDC(Some(self.0), dc);
            let _ = ValidateRect(Some(self.0), None);
            let _ = GdiFlush();
        }
    }

    fn fill(&self, colour: u32) {
        self.paint(0, colour, colour);
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        // SAFETY: Owned test window handle.
        let _ = unsafe { DestroyWindow(self.0) };
    }
}

fn pump() {
    let mut msg = MSG::default();
    // SAFETY: `msg` is a valid out-pointer for this thread's queue.
    while unsafe { PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE) }.as_bool() {
        // SAFETY: A message just taken from the queue.
        unsafe { DispatchMessageW(&msg) };
    }
}

const BLACK: u32 = 0;
const WHITE: u32 = 0x00FF_FFFF;
const RED: u32 = 0x0000_00FF;
const BLUE: u32 = 0x00FF_0000;

/// How far the backdrop window reaches past the glass on each side: further than the halo, so
/// that nothing else on the desktop counts as a change behind the glass.
const MARGIN: i32 = 40;

/// A glass window over a backdrop window of its own.
struct Scene {
    renderer: GlassRenderer,
    glass: Window,
    back: Window,
}

impl Scene {
    fn new(x: i32, y: i32, frost: Option<f32>) -> Option<Self> {
        let size = (120 + 2 * MARGIN, 80 + 2 * MARGIN);
        let back = Window::new(x - MARGIN, y - MARGIN, size, false);
        back.fill(BLACK);
        let glass = Window::new(x, y, (120, 80), true);
        let target = Hwnd::new(glass.0.0 as isize).expect("non-null HWND");
        let mut options = GlassOptions::default();
        if let Some(frost) = frost {
            options.look = LookParams {
                frost,
                ..options.look
            };
        }
        let Ok(mut renderer) = GlassRenderer::attach(target, CaptureConfig::default(), options)
        else {
            eprintln!("SKIPPED: capture unavailable");
            return None;
        };
        if !(0..50).any(|_| {
            matches!(
                renderer.render_frame(Some(Duration::from_millis(100))),
                Ok(true)
            )
        }) {
            eprintln!("SKIPPED: no frame drawn");
            return None;
        }
        Some(Self {
            renderer,
            glass,
            back,
        })
    }

    /// Renders one tick.
    fn tick(&mut self) -> bool {
        std::thread::sleep(Duration::from_millis(16));
        pump();
        self.renderer.render_frame(None).expect("frame")
    }

    /// Paints the backdrop until the glass draws: the capture can skip a frame together with its
    /// changed areas, and can be late under load.
    fn follow<T>(&mut self, colour: u32, mut seen: impl FnMut(&GlassRenderer) -> T) -> Vec<T> {
        let start = Instant::now();
        let mut ticks = 0;
        loop {
            if ticks % 10 == 0 {
                self.back.fill(colour);
            }
            ticks += 1;
            if self.tick() {
                break;
            }
            assert!(start.elapsed() < Duration::from_secs(5), "never drawn");
        }
        let mut drawn = vec![seen(&self.renderer)];
        drawn.extend(self.rest(seen));
        drawn
    }

    /// Paints the backdrop red up to `split` of the glass and blue from there, and takes it in.
    fn halves(&mut self, split: i32) {
        for tick in 0..40 {
            if tick % 10 == 0 {
                self.back.paint(MARGIN + split, RED, BLUE);
            }
            self.tick();
        }
    }

    fn move_glass(&self, x: i32, y: i32, width: i32, height: i32) {
        let flags = SWP_NOZORDER | SWP_NOACTIVATE;
        // SAFETY: Owned window.
        unsafe { SetWindowPos(self.glass.0, None, x, y, width, height, flags) }.expect("move");
    }

    /// Renders until 30 ticks in a row draw nothing and returns `seen` of each drawn one.
    fn rest<T>(&mut self, mut seen: impl FnMut(&GlassRenderer) -> T) -> Vec<T> {
        let start = Instant::now();
        let (mut quiet, mut drawn) = (0, Vec::new());
        while quiet < 30 {
            assert!(start.elapsed() < Duration::from_secs(20), "never rests");
            if self.tick() {
                quiet = 0;
                drawn.push(seen(&self.renderer));
            } else {
                quiet += 1;
            }
        }
        drawn
    }
}

/// The history the glass was drawn from: its size and its red, green and blue at `x` in the
/// middle row, `x` in parts of the width.
fn shown(r: &GlassRenderer, x: f32) -> ((u32, u32), [u16; 3]) {
    let view = r.calm_gpu.as_ref().and_then(|c| c.shown.clone());
    let view = view.expect("a calm picture");
    let (device, context) = (r.capture.device(), r.capture.context());
    let mut desc = D3D11_TEXTURE2D_DESC::default();
    let mut staging = None;
    let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
    // SAFETY: the view's resource is a 2D texture of four 16 bit channels; the staging copy
    // has its size and is CPU readable, and the pixel read is inside it.
    unsafe {
        let texture: ID3D11Texture2D = view
            .GetResource()
            .expect("resource")
            .cast()
            .expect("texture");
        texture.GetDesc(&mut desc);
        desc.Usage = D3D11_USAGE_STAGING;
        desc.BindFlags = 0;
        desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
        device
            .CreateTexture2D(&desc, None, Some(&mut staging))
            .expect("staging");
        let staging = staging.expect("staging");
        context.CopyResource(&staging, &texture);
        context
            .Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))
            .expect("map");
        let at = ((desc.Width as f32 * x) as usize) * 8
            + (desc.Height / 2) as usize * mapped.RowPitch as usize;
        let pixel = mapped.pData.cast::<u8>().add(at).cast::<[u16; 3]>().read();
        context.Unmap(&staging, 0);
        ((desc.Width, desc.Height), pixel)
    }
}

fn brightness(r: &GlassRenderer) -> u16 {
    shown(r, 0.5).1[1]
}

/// The capture rectangle the last drawn frame gave the shader.
fn uv_rect(r: &GlassRenderer) -> [f32; 4] {
    let (device, context) = (r.capture.device(), r.capture.context());
    let mut bound = [None];
    let mut staging = None;
    let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
    let mut values = [0.0f32; 8];
    // SAFETY: one slot into an array of one; the staging buffer is CPU readable and as large
    // as the constant buffer, whose first eight floats are read.
    unsafe {
        context.PSGetConstantBuffers(0, Some(&mut bound));
        let buffer = bound[0].take().expect("a buffer at slot 0");
        let mut desc = D3D11_BUFFER_DESC::default();
        buffer.GetDesc(&mut desc);
        desc.Usage = D3D11_USAGE_STAGING;
        desc.BindFlags = 0;
        desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
        device
            .CreateBuffer(&desc, None, Some(&mut staging))
            .expect("staging");
        let staging = staging.expect("staging");
        context.CopyResource(&staging, &buffer);
        context
            .Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))
            .expect("map");
        std::ptr::copy_nonoverlapping(mapped.pData.cast::<f32>(), values.as_mut_ptr(), 8);
        context.Unmap(&staging, 0);
    }
    [values[2], values[3], values[4], values[5]]
}

#[test]
fn a_calm_window_follows_in_steps_and_then_rests() {
    let Some(mut scene) = Scene::new(300, 500, None) else {
        return;
    };
    // Calm off: every drawn frame shows the old or the new backdrop, nothing between.
    let sample = |r: &GlassRenderer| r.sample_tiny_backdrop_bgra().expect("sample")[1];
    // No rest here: without calm our own presents can keep the frames coming.
    let start = Instant::now();
    let (mut off, mut ticks) = (Vec::<u8>::new(), 0);
    while off.last().is_none_or(|&v| v <= 250) {
        assert!(start.elapsed() < Duration::from_secs(5), "{off:?}");
        if ticks % 10 == 0 {
            scene.back.fill(WHITE);
        }
        ticks += 1;
        if scene.tick() {
            off.push(sample(&scene.renderer));
        }
    }
    assert!(off.iter().all(|&v| !(6..=250).contains(&v)), "{off:?}");
    assert!(scene.renderer.calm_gpu.is_none());

    scene.renderer.set_calm(calm(0.0, false));
    assert!(scene.renderer.calm_gpu.is_none());
    scene.renderer.set_calm(calm(0.3, false));
    assert!(scene.renderer.dirty);
    scene.rest(brightness);
    scene.renderer.set_calm(calm(0.3, false));
    assert!(!scene.renderer.dirty, "same value");

    for (colour, end) in [(BLACK, 0u16), (WHITE, u16::MAX)] {
        let seen = scene.follow(colour, brightness);
        let between = seen.iter().filter(|&&v| v > 1000 && v < 64_000).count();
        assert!(between >= 5, "{seen:?}");
        let rising = end > 0;
        assert!(
            seen.windows(2)
                .all(|w| w[0] == w[1] || (w[1] > w[0]) == rising),
            "{seen:?}"
        );
        assert_eq!(seen.last(), Some(&end), "{seen:?}");
        assert!((0..30).all(|_| !scene.tick()), "drawn at rest");
    }

    scene.renderer.set_calm(calm(0.0, false));
    assert!(scene.renderer.dirty && scene.renderer.calm_gpu.is_none());
    assert!(scene.tick());
    assert!(
        uv_rect(&scene.renderer)[2] < 0.9,
        "the live rectangle again"
    );
}

#[test]
fn a_held_picture_stands_still_until_let_go_or_moved() {
    let Some(mut scene) = Scene::new(600, 500, None) else {
        return;
    };
    scene.renderer.set_calm(calm(0.3, false));
    scene.rest(brightness);
    scene.renderer.set_calm(calm(0.3, true));
    scene.rest(brightness);

    scene.back.fill(WHITE);
    assert_eq!(
        scene.rest(brightness),
        Vec::<u16>::new(),
        "drawn while held"
    );
    assert_eq!(brightness(&scene.renderer), 0);

    scene.renderer.set_calm(calm(0.3, false));
    let seen = scene.follow(WHITE, brightness);
    assert_eq!(seen.last(), Some(&u16::MAX), "{seen:?}");
    assert!(seen.iter().any(|&v| v > 1000 && v < 64_000), "{seen:?}");

    scene.renderer.set_calm(calm(0.3, true));
    scene.rest(brightness);
    scene.back.fill(BLACK);
    scene.rest(brightness);
    assert_eq!(brightness(&scene.renderer), u16::MAX);
    scene.move_glass(640, 500, 120, 80);
    let seen = scene.rest(brightness);
    assert_eq!(seen, [0], "the current backdrop at once, held again");
}

#[test]
fn the_calm_glass_shows_what_is_behind_the_window_like_the_live_one() {
    // Inside the monitor, then 40 px off its left edge.
    for (x, split) in [(900, 60), (-40, 80)] {
        for frost in [0.0, 0.5] {
            let Some(mut scene) = Scene::new(x, 500, Some(frost)) else {
                return;
            };
            scene.halves(split);
            scene.renderer.dirty = true;
            assert!(scene.tick());
            let live = uv_rect(&scene.renderer);
            let monitor = scene
                .renderer
                .last_frame
                .as_ref()
                .expect("frame")
                .monitor_rect();
            let visible = 120 - (monitor.left - x).max(0) as u32;
            if x < 0 && visible == 120 {
                eprintln!("SKIPPED: a monitor left of the primary one");
                continue;
            }

            scene.renderer.set_calm(calm(0.3, false));
            // Read right after each drawn frame: a later comparison of pixels uses the same slot.
            let drawn = scene.rest(uv_rect);
            assert_eq!(drawn.last(), Some(&[0.0, 0.0, 1.0, 1.0]), "{drawn:?}");
            assert!(live[2] < 0.9);
            let (size, left) = shown(&scene.renderer, 0.2);
            let (_, right) = shown(&scene.renderer, 0.8);
            let case = (x, frost, size, left, right);
            // The blur mixes the halves a little.
            assert!(left[0] / 4 > left[2], "{case:?}");
            assert!(right[2] / 4 > right[0], "{case:?}");
            if frost == 0.0 {
                assert_eq!(size, (visible, 80), "{case:?}");
                assert!(left[0] > 60_000 && right[2] > 60_000, "{case:?}");
            }
        }
    }
}

#[test]
fn every_area_counts_as_the_live_path_counts_it_unless_it_is_our_present() {
    let monitor = screen(0, 0, 1000, 800);
    let window = screen(300, 300, 100, 80);
    let starts = [
        0, 259, 267, 268, 269, 299, 300, 350, 399, 400, 431, 432, 900,
    ];
    let lengths = [1, 8, 9, 32, 33, 140];
    let glass = region(300, 300, 100, 80);
    let inside = |a: TextureRegion| {
        a.x >= 300 && a.y >= 300 && a.x + a.width <= 400 && a.y + a.height <= 380
    };
    let mut cases = 0;
    for x in starts {
        for width in lengths {
            for y in starts {
                for height in [1, 9, 140] {
                    let a = region(x, y, width, height);
                    let live = dirty_regions_intersect_window(
                        Some(&[a]),
                        window,
                        monitor,
                        (1000, 800),
                        DEFAULT_BLUR_HALO_PX,
                    );
                    for presented in [false, true] {
                        let mut state = CalmState::default();
                        state.set(calm(1.0, false));
                        if presented {
                            state.presented(window);
                        }
                        // A small change under the glass beside no whole is still a change.
                        let got = state.changed(Some(&[a]), window, monitor, (1000, 800));
                        assert_eq!(got, live, "{a:?} {presented}");
                        if presented && !inside(a) {
                            state.presented(window);
                            let both = [glass, a];
                            let got = state.changed(Some(&both), window, monitor, (1000, 800));
                            assert_eq!(got, live, "echo and {a:?}");
                        }
                        cases += 1;
                    }
                }
            }
        }
    }
    assert_eq!(cases, 13 * 6 * 13 * 3 * 2);
}

#[test]
fn a_present_reported_in_pieces_is_not_a_change_but_a_part_of_it_is() {
    let monitor = screen(-500, -100, 1000, 800);
    // Partly off the monitor: only the part on it is reported.
    for (window, on) in [
        (screen(-200, 0, 96, 80), region(300, 100, 96, 80)),
        (screen(-548, 0, 96, 80), region(0, 100, 48, 80)),
    ] {
        for count in [1u32, 2, 4, 8] {
            for upright in [false, true] {
                let pieces: Vec<_> = (0..count)
                    .map(|i| {
                        let (w, h) = (on.width / count, on.height / count);
                        if upright {
                            region(on.x + i * w, on.y, w, on.height)
                        } else {
                            region(on.x, on.y + i * h, on.width, h)
                        }
                    })
                    .collect();
                let mut state = CalmState::default();
                state.set(calm(1.0, false));
                state.presented(window);
                let got = state.changed(Some(&pieces), window, monitor, (1000, 800));
                assert!(!got, "{window:?} {pieces:?}");
                for gap in (0..count).filter(|_| count > 1) {
                    let mut rest = pieces.clone();
                    rest.remove(gap as usize);
                    state.presented(window);
                    let got = state.changed(Some(&rest), window, monitor, (1000, 800));
                    assert!(got, "{window:?} {rest:?}");
                }
            }
        }
    }
}

/// The red of the calm picture left and right of the middle, where the blur mixes the halves.
fn mixed(r: &GlassRenderer) -> [u16; 2] {
    [shown(r, 0.4).1[0], shown(r, 0.6).1[0]]
}

fn near(a: [u16; 2], b: [u16; 2]) -> bool {
    a.iter().zip(b).all(|(&a, b)| a.abs_diff(b) < 600)
}

fn set_frost(r: &mut GlassRenderer, frost: f32) {
    let look = r.options.look;
    r.set_look(LookParams { frost, ..look });
}

/// What calm shows when it starts anew.
fn fresh(scene: &mut Scene) -> [u16; 2] {
    scene.renderer.set_calm(calm(0.0, false));
    scene.renderer.set_calm(calm(0.3, false));
    scene.rest(|_| ());
    mixed(&scene.renderer)
}

#[test]
fn a_new_amount_of_blur_is_reached_on_a_still_backdrop() {
    let Some(mut scene) = Scene::new(300, 660, Some(0.2)) else {
        return;
    };
    scene.halves(60);
    let thin = fresh(&mut scene);

    set_frost(&mut scene.renderer, 0.9);
    scene.rest(|_| ());
    let followed = mixed(&scene.renderer);
    let thick = fresh(&mut scene);
    assert!(!near(thin, thick), "probe sees no blur: {thin:?} {thick:?}");
    assert!(near(followed, thick), "{followed:?} {thick:?}");

    // Held, the picture stays; let go, it follows to the new amount.
    scene.renderer.set_calm(calm(0.3, true));
    scene.rest(|_| ());
    set_frost(&mut scene.renderer, 0.2);
    scene.rest(|_| ());
    assert_eq!(mixed(&scene.renderer), thick, "moved while held");
    scene.renderer.set_calm(calm(0.3, false));
    scene.rest(|_| ());
    let followed = mixed(&scene.renderer);
    assert!(near(followed, thin), "{followed:?} {thin:?}");

    // To no blur and back: the history takes the new size at once.
    set_frost(&mut scene.renderer, 0.0);
    assert!(scene.tick());
    assert_eq!(shown(&scene.renderer, 0.5).0, (120, 80));
    set_frost(&mut scene.renderer, 0.2);
    assert!(scene.tick());
    assert!(near(mixed(&scene.renderer), thin));
}

#[test]
fn hold_freezes_on_the_way_and_a_resize_or_move_jumps_to_the_backdrop() {
    for (frost, x) in [(0.0, 600), (0.5, 900)] {
        let Some(mut scene) = Scene::new(x, 660, Some(frost)) else {
            return;
        };
        scene.renderer.set_calm(calm(0.5, false));
        scene.rest(brightness);
        let on_the_way = |scene: &mut Scene, colour, done: fn(u16) -> bool| {
            for tick in 0.. {
                assert!(tick < 300, "never moved");
                if tick % 10 == 0 {
                    scene.back.fill(colour);
                }
                scene.tick();
                if done(brightness(&scene.renderer)) {
                    break;
                }
            }
        };

        on_the_way(&mut scene, WHITE, |v| v > 3000);
        scene.renderer.set_calm(calm(0.5, true));
        scene.rest(brightness);
        let frozen = brightness(&scene.renderer);
        assert!(frozen > 3000 && frozen < 60_000, "{frost}: {frozen}");

        scene.move_glass(x, 660, 100, 60);
        assert!(scene.tick());
        assert_eq!(brightness(&scene.renderer), u16::MAX, "resize, {frost}");
        if frost == 0.0 {
            assert_eq!(shown(&scene.renderer, 0.5).0, (100, 60));
        }

        scene.renderer.set_calm(calm(0.5, false));
        scene.rest(brightness);
        on_the_way(&mut scene, BLACK, |v| v < 60_000);
        assert!(brightness(&scene.renderer) > 3000);
        scene.move_glass(x + 8, 668, 100, 60);
        assert!(scene.tick());
        assert_eq!(brightness(&scene.renderer), 0, "move, {frost}");
    }
}
