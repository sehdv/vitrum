//! A frame without a list of changed areas changes only the watches whose pixels differ.

use std::time::{Duration, Instant};

use windows::Win32::Foundation::{COLORREF, HWND, RECT};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_SHADER_RESOURCE, D3D11_SUBRESOURCE_DATA, D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT,
    ID3D11Texture2D,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_R16G16B16A16_FLOAT, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Gdi::{
    CreateSolidBrush, DeleteObject, FillRect, GdiFlush, GetDC, ReleaseDC, ValidateRect,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, DispatchMessageW, MSG, PM_REMOVE, PeekMessageW,
    SW_SHOWNOACTIVATE, ShowWindow, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_POPUP,
};

use super::{GlassOptions, GlassRenderer};
use crate::backdrop_feed::{WatchFeed, note_unlisted};
use crate::d3d::D3dContext;
use crate::sensor::BackdropEventKind::{self, Changed, Still};
use crate::sensor::{Watch, WatchId, WatchRect, WatchState};
use crate::types::{CaptureConfig, Hwnd, ScreenRect, TextureRegion};

const fn area(x: f32, y: f32, width: f32, height: f32) -> WatchRect {
    WatchRect {
        x,
        y,
        width,
        height,
    }
}

#[test]
fn only_watches_whose_pixels_differ_hear_an_unlisted_frame() {
    // Left, right, whole, partly outside, fractional, outside a 120x80 window.
    let rects = [
        area(0.0, 0.0, 60.0, 80.0),
        area(60.0, 0.0, 60.0, 80.0),
        WatchRect::ALL,
        area(-50.0, -50.0, 60.0, 60.0),
        area(70.5, 10.5, 8.0, 8.0),
        area(200.0, 0.0, 60.0, 80.0),
    ];
    // Differing pixels, the comparison that fails, who hears a change, comparisons made.
    type Case = (&'static [(f64, f64)], Option<usize>, &'static [u32], usize);
    let cases: [Case; 8] = [
        (&[], None, &[], 1),
        (&[(30.0, 40.0)], None, &[0, 2], 6),
        (&[(90.0, 40.0)], None, &[1, 2], 6),
        (&[(5.0, 5.0)], None, &[0, 2, 3], 6),
        (&[(75.0, 15.0)], None, &[1, 2, 4], 6),
        (&[(30.0, 40.0)], Some(0), &[0, 1, 2, 3, 4], 1),
        (&[(30.0, 40.0)], Some(2), &[0, 1, 2, 3, 4], 3),
        (&[(90.0, 40.0)], Some(4), &[1, 2, 3, 4], 5),
    ];
    for (differing, fail_at, woke, compared) in cases {
        let start = Instant::now();
        let mut state = WatchState::default();
        for (id, rect) in (0..).zip(rects) {
            let watch = Watch::new(rect, Duration::from_millis(20));
            assert!(state.set(WatchId(id), Some(watch), start));
        }
        let rested = start + Duration::from_millis(30);
        state.poll(rested);
        let mut calls = 0;
        let differs = note_unlisted(&mut state, rested, (120, 80), |[l, t, r, b]| {
            calls += 1;
            let same = !differing
                .iter()
                .any(|&(x, y)| x >= l && x < r && y >= t && y < b);
            (fail_at != Some(calls - 1)).then_some(same)
        });
        let heard: Vec<_> = state.poll(rested).iter().map(|e| e.id.0).collect();
        let case = (differing, fail_at);
        assert_eq!(heard, woke, "{case:?}");
        assert_eq!(calls, compared, "{case:?}");
        assert_eq!(
            differs,
            !differing.is_empty() || fail_at.is_some(),
            "{case:?}"
        );
    }
}

/// A 200x120 monitor as a texture, black but for `white` pixels.
fn screen(d3d: &D3dContext, format: DXGI_FORMAT, white: &[(u32, u32)]) -> ID3D11Texture2D {
    let bytes = if format == DXGI_FORMAT_B8G8R8A8_UNORM {
        4
    } else {
        8
    };
    let mut pixels = vec![0u8; 200 * 120 * bytes];
    for &(x, y) in white {
        pixels[(y * 200 + x) as usize * bytes..][..bytes].fill(255);
    }
    let desc = D3D11_TEXTURE2D_DESC {
        Width: 200,
        Height: 120,
        MipLevels: 1,
        ArraySize: 1,
        Format: format,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Usage: D3D11_USAGE_DEFAULT,
        BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
        CPUAccessFlags: 0,
        MiscFlags: 0,
    };
    let init = D3D11_SUBRESOURCE_DATA {
        pSysMem: pixels.as_ptr().cast(),
        SysMemPitch: 200 * bytes as u32,
        SysMemSlicePitch: 0,
    };
    let mut texture = None;
    // SAFETY: `pixels` holds every row of `desc`.
    unsafe {
        d3d.device
            .CreateTexture2D(&desc, Some(&init), Some(&mut texture))
    }
    .expect("texture");
    texture.expect("texture")
}

/// A watch feed over made up frames, with a clock of its own.
struct Feed {
    d3d: D3dContext,
    feed: WatchFeed,
    now: Instant,
    window: ScreenRect,
}

impl Feed {
    /// Watches on the left half, the right half, all and a fractional spot of a 120x80 window.
    fn watch(&mut self) {
        let rects = [
            area(0.0, 0.0, 60.0, 80.0),
            area(60.0, 0.0, 60.0, 80.0),
            WatchRect::ALL,
            area(70.5, 10.5, 8.0, 8.0),
        ];
        for (id, rect) in (0..).zip(rects) {
            let mut watch = Watch::new(rect, Duration::from_millis(100));
            watch.min_change_px = 1;
            assert!(self.feed.state.set(WatchId(id), Some(watch), self.now));
        }
    }

    /// Notes a frame showing `white`, and returns who hears `Changed`; all have to be at rest
    /// again afterwards.
    fn note(&mut self, white: &[(u32, u32)], dirty: Option<&[TextureRegion]>) -> Vec<u32> {
        self.frame(DXGI_FORMAT_B8G8R8A8_UNORM, white, dirty, true)
    }

    fn frame(
        &mut self,
        format: DXGI_FORMAT,
        white: &[(u32, u32)],
        dirty: Option<&[TextureRegion]>,
        with_pixels: bool,
    ) -> Vec<u32> {
        let texture = screen(&self.d3d, format, white);
        let monitor = ScreenRect::from_xywh(0, 0, 200, 120);
        let pixels = with_pixels.then_some((&self.d3d.device, &self.d3d.context, &texture));
        self.now += Duration::from_secs(1);
        let frame = Some((dirty, monitor, (200, 120)));
        self.feed.note_with(self.now, self.window, frame, pixels);
        let woke = self.feed.poll(self.now);
        self.now += Duration::from_secs(1);
        self.feed.poll(self.now);
        woke.iter()
            .filter(|e| e.kind == Changed)
            .map(|e| e.id.0)
            .collect()
    }
}

#[test]
fn a_feed_compares_with_what_it_saw_last() {
    let mut f = Feed {
        d3d: D3dContext::new().expect("D3D11 device"),
        feed: WatchFeed::default(),
        now: Instant::now(),
        window: ScreenRect::from_xywh(40, 20, 120, 80),
    };
    f.watch();
    let none: [u32; 0] = [];
    let (left, right) = ((50, 30), (100, 30));
    // The first note counts everything; the watches start as changing, so they only rest.
    assert_eq!(f.note(&[], None), none);
    assert_eq!(f.note(&[], None), none, "same pixels");
    assert_eq!(f.note(&[left], None), [0, 2], "left");
    assert_eq!(f.note(&[left], None), none, "seen");
    assert_eq!(f.note(&[left, right], None), [1, 2], "right");
    // The first column of the right half, and the spot of the fractional watch.
    assert_eq!(f.note(&[left, right, (100, 20)], None), [1, 2], "edge");
    let spot = [left, right, (100, 20), (110, 30)];
    assert_eq!(f.note(&spot, None), [1, 2, 3], "fraction");
    assert_eq!(f.note(&[left], None), [1, 2, 3], "right goes");
    // Beside the window, on all four sides.
    let beside = [left, (39, 30), (160, 30), (50, 19), (50, 100)];
    assert_eq!(f.note(&beside, None), none, "beside");

    // A listed change is not heard again from the next frame without a list.
    let listed = [TextureRegion {
        x: 100,
        y: 30,
        width: 1,
        height: 1,
    }];
    assert_eq!(f.note(&[left, right], Some(&listed)), [1, 2], "listed");
    assert_eq!(f.note(&[left, right], None), none, "after listed");
    assert_eq!(f.note(&[left, right], Some(&[])), none, "empty list");

    // No pixels, as from a still source, and pixels that cannot be compared: everything.
    let all = [0, 1, 2, 3];
    let bgra = DXGI_FORMAT_B8G8R8A8_UNORM;
    assert_eq!(f.frame(bgra, &[left, right], None, false), all, "no pixels");
    for _ in 0..2 {
        let float = DXGI_FORMAT_R16G16B16A16_FLOAT;
        assert_eq!(f.frame(float, &[], None, true), all, "float");
    }

    // A move and a pause count everything, and the next comparison is with the new place.
    assert_eq!(f.note(&[left], None), all, "comparable again");
    f.window = ScreenRect::from_xywh(30, 20, 120, 80);
    assert_eq!(f.note(&[left], None), all, "moved");
    assert_eq!(f.note(&[left], None), none, "after the move");
    f.feed.pause();
    assert_eq!(f.note(&[], None), all, "paused");
    assert_eq!(f.note(&[], None), none, "after the pause");

    // Partly off the monitor: what is not captured does not differ.
    f.window = ScreenRect::from_xywh(-60, 20, 120, 80);
    assert_eq!(f.note(&[], None), all, "half off");
    assert_eq!(f.note(&[], None), none, "half off, same");
    assert_eq!(f.note(&[(0, 30)], None), [1, 2], "half off, right");

    // Without watches the copy goes, and watches added again start over.
    for id in 0..4 {
        f.feed.state.set(WatchId(id), None, f.now);
    }
    assert_eq!(f.note(&[], None), none, "no watches");
    assert!(f.feed.looked.is_none());
    f.watch();
    assert_eq!(f.note(&[(0, 30)], None), none, "watched again");
    assert_eq!(f.note(&[(0, 30)], None), none, "watched again, same");
}

/// A fixed xorshift sequence.
struct Rng(u32);

impl Rng {
    fn below(&mut self, n: i32) -> i32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 % n as u32) as i32
    }
}

/// Random watches, windows and pixel changes, against the pixels counted one by one.
#[test]
fn attack_a_watch_hears_exactly_the_changes_of_its_own_pixels() {
    let d3d = D3dContext::new().expect("D3D11 device");
    // Window rects on a 200x120 monitor: inside, off each side, larger, off it, empty.
    let windows = [
        (40, 20, 120, 80),
        (-60, 20, 120, 80),
        (140, 20, 120, 80),
        (40, -30, 120, 80),
        (40, 90, 120, 80),
        (-70, -50, 120, 80),
        (-20, -20, 260, 180),
        (199, 119, 120, 80),
        (300, 20, 120, 80),
        (40, 20, 0, 0),
        (41, 21, 1, 1),
    ];
    let rects = [
        area(0.0, 0.0, 60.0, 80.0),
        area(60.0, 0.0, 60.0, 80.0),
        WatchRect::ALL,
        area(70.5, 10.5, 8.0, 8.0),
        area(59.75, 0.25, 1.5, 79.5),
        area(-10.5, -10.5, 11.5, 11.5),
        area(119.0, 79.0, 50.0, 50.0),
        area(0.0, 0.0, 0.5, 0.5),
        area(-500.0, 0.0, 100.0, 100.0),
        area(f32::NAN, 0.0, 10.0, 10.0),
        area(10.0, 10.0, 0.0, 10.0),
    ];
    let mut rng = Rng(0x9E37_79B9);
    let (mut frames, mut heard_some) = (0, 0);
    for (n, (x, y, width, height)) in windows.into_iter().enumerate() {
        // Also a monitor left of and above the origin.
        let (mx, my) = if n % 2 == 0 { (0, 0) } else { (-200, -50) };
        let monitor = ScreenRect::from_xywh(mx, my, 200, 120);
        let window = ScreenRect::from_xywh(mx + x, my + y, width, height);
        let mut feed = WatchFeed::default();
        let mut now = Instant::now();
        let mins: Vec<u32> = rects
            .iter()
            .map(|_| [1, 16, 300][rng.below(3) as usize])
            .collect();
        for (id, (&rect, &min)) in (0..).zip(rects.iter().zip(&mins)) {
            let mut watch = Watch::new(rect, Duration::from_millis(100));
            watch.min_change_px = min;
            assert!(feed.state.set(WatchId(id), Some(watch), now));
        }
        let mut white: Vec<(u32, u32)> = Vec::new();
        for step in 0..60 {
            let mut differing = Vec::new();
            for _ in 0..if step == 0 { 0 } else { rng.below(4) } {
                // Mostly on the window's edges and the halves' border.
                let mut at = |size: i32| {
                    let edges = [-1, 0, 1, 59, 60, 61, size - 1, size];
                    match rng.below(2) {
                        0 => edges[rng.below(8) as usize],
                        _ => rng.below(size + 20) - 10,
                    }
                };
                let pixel = (x + at(width), y + at(height));
                if !(0..200).contains(&pixel.0) || !(0..120).contains(&pixel.1) {
                    continue;
                }
                let pixel = (pixel.0 as u32, pixel.1 as u32);
                if differing.contains(&pixel) {
                    continue;
                }
                differing.push(pixel);
                match white.iter().position(|&w| w == pixel) {
                    Some(i) => {
                        white.remove(i);
                    }
                    None => white.push(pixel),
                }
            }
            let listed = rng.below(3) == 0;
            let dirty: Vec<_> = differing
                .iter()
                .map(|&(x, y)| TextureRegion {
                    x,
                    y,
                    width: 1,
                    height: 1,
                })
                .collect();
            let texture = screen(&d3d, DXGI_FORMAT_B8G8R8A8_UNORM, &white);
            now += Duration::from_secs(1);
            let dirty = listed.then_some(&dirty[..]);
            feed.note_with(
                now,
                window,
                Some((dirty, monitor, (200, 120))),
                Some((&d3d.device, &d3d.context, &texture)),
            );
            let heard: Vec<u32> = feed
                .poll(now)
                .iter()
                .filter(|e| e.kind == Changed)
                .map(|e| e.id.0)
                .collect();
            now += Duration::from_secs(1);
            feed.poll(now);

            let mut expected = Vec::new();
            for (id, (rect, &min)) in (0..).zip(rects.iter().zip(&mins)) {
                let (rx, ry) = (f64::from(rect.x), f64::from(rect.y));
                let (rw, rh) = (f64::from(rect.width), f64::from(rect.height));
                if step == 0 || rx.is_nan() || rw <= 0.0 {
                    continue;
                }
                let (l, t) = (rx.max(0.0), ry.max(0.0));
                let r = (rx + rw).min(f64::from(width));
                let b = (ry + rh).min(f64::from(height));
                let need = f64::from(min);
                if l >= r || t >= b {
                    continue;
                }
                // Each differing pixel in window pixels.
                let local = differing
                    .iter()
                    .map(|&(px, py)| (f64::from(px as i32 - x), f64::from(py as i32 - y)));
                let hears = if listed {
                    let overlap = |(px, py): (f64, f64)| {
                        (r.min(px + 1.0) - l.max(px)).max(0.0)
                            * (b.min(py + 1.0) - t.max(py)).max(0.0)
                    };
                    local.map(overlap).sum::<f64>() >= need
                } else {
                    (r - l) * (b - t) >= need
                        && local.into_iter().any(|(px, py)| {
                            px >= l.floor() && px < r.ceil() && py >= t.floor() && py < b.ceil()
                        })
                };
                if hears {
                    expected.push(id);
                }
            }
            let case = (window, monitor, step, listed, &differing);
            assert_eq!(heard, expected, "{case:?}");
            frames += 1;
            heard_some += u32::from(!expected.is_empty());
        }
    }
    assert_eq!(frames, 11 * 60);
    assert!(heard_some > 100, "{heard_some}");
}

/// A comparison that fails at any place ends the comparing, and nothing is taken as unchanged
/// without an answer.
#[test]
fn attack_a_failing_comparison_at_every_place() {
    let lefts = [0.0, 60.0, 0.0, 30.0];
    let mut cases = 0;
    for differing in 0..16u32 {
        for fail_at in 0..6 {
            let start = Instant::now();
            let mut state = WatchState::default();
            for (id, &left) in (0..).zip(&lefts) {
                let rect = area(left, 0.0, 10.0, 10.0);
                let watch = Watch::new(rect, Duration::from_millis(20));
                assert!(state.set(WatchId(id), Some(watch), start));
            }
            let rested = start + Duration::from_millis(30);
            state.poll(rested);
            let mut calls = 0;
            note_unlisted(&mut state, rested, (120, 80), |_| {
                let call = calls;
                calls += 1;
                // Call 0 is the whole window; call n is watch n - 1.
                let same = match call {
                    0 => differing == 0,
                    n => differing & (1 << (n - 1)) == 0,
                };
                (call != fail_at).then_some(same)
            });
            let heard: Vec<u32> = state.poll(rested).iter().map(|e| e.id.0).collect();
            let whole_same = differing == 0 && fail_at != 0;
            let expected: Vec<u32> = (0..4)
                .filter(|&id| !whole_same && (id + 1 >= fail_at || differing & (1 << id) != 0))
                .collect();
            assert_eq!(heard, expected, "{differing:b} fails at {fail_at}");
            let made = match () {
                () if fail_at == 0 || whole_same => 1,
                () => 5.min(fail_at + 1),
            };
            assert_eq!(calls, made, "{differing:b} fails at {fail_at}");
            cases += 1;
        }
    }
    assert_eq!(cases, 96);
}

/// Our present hides a change of exactly its rect from the list; the next frame without one
/// still finds it.
#[test]
fn attack_a_change_hidden_by_our_present_is_found_later() {
    let mut f = Feed {
        d3d: D3dContext::new().expect("D3D11 device"),
        feed: WatchFeed::default(),
        now: Instant::now(),
        window: ScreenRect::from_xywh(40, 20, 120, 80),
    };
    f.watch();
    f.note(&[], None);
    let glass = [TextureRegion {
        x: 40,
        y: 20,
        width: 120,
        height: 80,
    }];
    f.feed.presented(f.window, None);
    let none: [u32; 0] = [];
    assert_eq!(f.note(&[(50, 30)], Some(&glass)), none);
    assert_eq!(f.note(&[(50, 30)], None), [0, 2]);
}

const BLACK: u32 = 0;
const WHITE: u32 = 0x00FF_FFFF;
/// The backdrop window reaches this far past the 120x80 glass.
const MARGIN: i32 = 40;

struct Window(HWND);

impl Window {
    fn new(x: i32, y: i32, width: i32, height: i32, glass: bool) -> Self {
        let mut ex = WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST;
        if glass {
            ex |= WS_EX_NOREDIRECTIONBITMAP;
        }
        let class = windows_core::w!("STATIC");
        // SAFETY: The system class needs no registration; no handle is passed in.
        let hwnd = unsafe {
            CreateWindowExW(
                ex, class, class, WS_POPUP, x, y, width, height, None, None, None, None,
            )
        }
        .expect("create test HWND");
        // SAFETY: Owned window, shown without activating.
        let _ = unsafe { ShowWindow(hwnd, SW_SHOWNOACTIVATE) };
        pump();
        Self(hwnd)
    }

    fn paint(&self, left: i32, right: i32, colour: u32) {
        pump();
        let area = RECT {
            left,
            top: 0,
            right,
            bottom: 1000,
        };
        // SAFETY: Owned window; the DC and brush are released before returning.
        unsafe {
            let dc = GetDC(Some(self.0));
            let brush = CreateSolidBrush(COLORREF(colour));
            FillRect(dc, &area, brush);
            let _ = DeleteObject(brush.into());
            ReleaseDC(Some(self.0), dc);
            let _ = ValidateRect(Some(self.0), None);
            let _ = GdiFlush();
        }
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
    // SAFETY: `msg` is a valid out-pointer; the message dispatched was just taken.
    while unsafe { PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE) }.as_bool() {
        unsafe { DispatchMessageW(&msg) };
    }
}

/// The events of the left, right and whole watch.
type Heard = [Vec<BackdropEventKind>; 3];

/// A watched glass over its own backdrop, with a small window far away that is painted three
/// times per tick: two frames then wait in the pool and the capture drops the list.
struct Scene {
    renderer: GlassRenderer,
    back: Window,
    _glass: Window,
    noise: Window,
    ticks: u32,
    unlisted: u32,
}

impl Scene {
    fn new() -> Option<Self> {
        let (x, y) = (700, 900);
        let (w, h) = (120 + 2 * MARGIN, 80 + 2 * MARGIN);
        let back = Window::new(x - MARGIN, y - MARGIN, w, h, false);
        back.paint(0, w, BLACK);
        let glass = Window::new(x, y, 120, 80, true);
        let noise = Window::new(x, 60, 20, 20, false);
        let target = Hwnd::new(glass.0.0 as isize).expect("non-null HWND");
        let options = GlassOptions::default();
        let Ok(renderer) = GlassRenderer::attach(target, CaptureConfig::default(), options) else {
            eprintln!("SKIPPED: capture unavailable");
            return None;
        };
        let mut scene = Self {
            renderer,
            back,
            _glass: glass,
            noise,
            ticks: 0,
            unlisted: 0,
        };
        let wait = Some(Duration::from_millis(100));
        if !(0..50).any(|_| matches!(scene.renderer.render_frame(wait), Ok(true))) {
            eprintln!("SKIPPED: no frame drawn");
            return None;
        }
        // The new windows may still be fading in.
        scene.run(1500, None);
        scene.watch();
        Some(scene)
    }

    fn watch(&mut self) {
        // The middle rows: a desktop may draw its own things over the edges.
        let rects = [
            area(0.0, 16.0, 60.0, 40.0),
            area(60.0, 16.0, 60.0, 40.0),
            area(0.0, 16.0, 120.0, 40.0),
        ];
        for (id, rect) in (0..).zip(rects) {
            let watch = Watch::new(rect, Duration::from_millis(500));
            assert!(self.renderer.set_watch(WatchId(id), Some(watch)));
        }
    }

    fn tick(&mut self, heard: &mut Heard) {
        for _ in 0..3 {
            self.ticks += 1;
            self.noise
                .paint(0, 20, if self.ticks % 2 == 0 { BLACK } else { WHITE });
            std::thread::sleep(Duration::from_millis(20));
        }
        self.renderer.render_frame(None).expect("frame");
        let frame = self.renderer.last_frame.as_ref().expect("frame");
        self.unlisted += u32::from(frame.dirty_regions().is_none());
        for event in self.renderer.take_backdrop_events() {
            heard[event.id.0 as usize].push(event.kind);
        }
    }

    /// Ticks for a while; `moving` repaints that backdrop span on every tick.
    fn run(&mut self, millis: u64, moving: Option<(i32, i32)>) -> Heard {
        let mut heard = Heard::default();
        let start = Instant::now();
        let mut white = false;
        while start.elapsed() < Duration::from_millis(millis) {
            if let Some((left, right)) = moving {
                white = !white;
                self.back
                    .paint(left, right, if white { WHITE } else { BLACK });
            }
            self.tick(&mut heard);
        }
        heard
    }
}

#[test]
fn a_resting_half_hears_nothing_while_the_other_moves() {
    let Some(mut scene) = Scene::new() else {
        return;
    };
    let quiet = Heard::default;
    let left = |kind| [vec![kind], vec![], vec![kind]];
    let all = |kind| [vec![kind], vec![kind], vec![kind]];
    let half = Some((MARGIN, MARGIN + 60));

    assert_eq!(scene.run(2000, None), all(Still), "first");
    assert_eq!(scene.run(1500, None), quiet(), "at rest");
    assert!(scene.unlisted > 10, "lists kept: {}", scene.unlisted);
    for round in 0..2 {
        assert_eq!(scene.run(1200, half), left(Changed), "moves {round}");
        // The last paint may still be on its way.
        assert_eq!(scene.run(1800, None), left(Still), "stops {round}");
    }
}
