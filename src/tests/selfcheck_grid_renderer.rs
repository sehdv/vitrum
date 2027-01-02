//! The brightness grid in the renderer: when it is read and what it shows.

use std::time::{Duration, Instant};

use windows::Win32::Foundation::{COLORREF, HWND, RECT};
use windows::Win32::Graphics::Direct3D::D3D11_PRIMITIVE_TOPOLOGY_POINTLIST;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_R8G8B8A8_UNORM,
    DXGI_FORMAT_R10G10B10A2_UNORM, DXGI_FORMAT_R16G16B16A16_FLOAT, DXGI_SAMPLE_DESC,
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

use super::{Capture, GlassOptions, GlassRenderer};
use crate::backdrop::{BackdropArea, BackdropImage};
use crate::backdrop_feed::{GridState, changed_behind};
use crate::backdrop_grid::BackdropGrid;
use crate::calm::CalmParams;
use crate::d3d::D3dContext;
use crate::dirty::{DEFAULT_BLUR_HALO_PX, dirty_regions_intersect_window, union_window_dirty_rect};
use crate::look::LookParams;
use crate::types::{CaptureConfig, CaptureError, Hwnd, ScreenRect, TextureRegion};

const RED: [u8; 3] = [255, 0, 0];
const GREEN: [u8; 3] = [0, 255, 0];
const BLUE: [u8; 3] = [0, 0, 255];

#[test]
fn a_grid_is_due_after_a_change_or_a_move_at_most_every_100_ms() {
    let mut state = GridState::default();
    state.set(true);
    let start = Instant::now();
    // (ms, window x, changed, reader free, due)
    #[rustfmt::skip]
    let ticks = [
        (0, 0, false, true, true), // the first one
        (10, 0, false, true, false),
        (20, 0, true, true, false), // inside the pause
        (99, 0, false, true, false),
        (100, 0, false, true, true), // the pause is over
        (500, 0, false, true, false), // at rest
        (501, 1, false, true, true), // moved
        (550, 2, false, true, false),
        (600, 2, false, true, false),
        (601, 2, false, true, true),
        (800, 2, true, false, true), // the reader is busy
        (801, 2, false, false, true),
        (900, 2, false, true, true),
        (2000, 2, false, true, false),
    ];
    for (ms, x, changed, free, due) in ticks {
        let now = start + Duration::from_millis(ms);
        let window = ScreenRect::from_xywh(x, 0, 100, 100);
        assert_eq!(state.due(now, window, changed), due, "at {ms} ms");
        if due && free {
            state.asked(now);
        }
    }
}

#[test]
fn our_own_present_is_not_a_change_but_anything_else_is() {
    let window = ScreenRect::from_xywh(300, 300, 100, 80);
    let monitor = ScreenRect::from_xywh(0, 0, 1000, 800);
    let partial = ScreenRect::from_xywh(10, 20, 30, 40); // in window px
    let area = |x, y, width, height| TextureRegion {
        x,
        y,
        width,
        height,
    };
    let (glass, part, other) = (
        area(300, 300, 100, 80),
        area(310, 320, 30, 40),
        area(310, 320, 5, 5),
    );
    // (grid on, what the new frame reports, changed)
    let cases: [(bool, Option<&[TextureRegion]>, bool); 7] = [
        (true, Some(&[glass]), false),
        (true, Some(&[part]), false),
        (true, Some(&[other]), true),
        (true, Some(&[glass, other]), true),
        (true, Some(&[]), false),
        (true, None, true),
        (false, Some(&[glass]), true),
    ];
    for (on, dirty, changed) in cases {
        let mut state = GridState::default();
        state.set(on);
        state.presented(window, Some(partial));
        let got = changed_behind(&mut state.echo, dirty, window, monitor, (1000, 800));
        assert_eq!(got, changed, "{on} {dirty:?}");
    }
}

struct Window(HWND);

impl Window {
    fn new(x: i32, y: i32, (width, height): (i32, i32), glass: bool, show: bool) -> Self {
        let mut ex = WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        if glass {
            ex |= WS_EX_NOREDIRECTIONBITMAP;
        }
        if show {
            ex |= WS_EX_TOPMOST;
        }
        // SAFETY: The system `STATIC` class needs no registration; no handle is passed in.
        let hwnd = unsafe {
            CreateWindowExW(
                ex,
                windows_core::w!("STATIC"),
                windows_core::w!("vitrum-grid"),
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
        if show {
            // SAFETY: Owned window, shown without activating.
            let _ = unsafe { ShowWindow(hwnd, SW_SHOWNOACTIVATE) };
            pump();
        }
        Self(hwnd)
    }

    fn hwnd(&self) -> Hwnd {
        Hwnd(self.0.0 as isize)
    }

    fn place(&self, x: i32, y: i32) {
        let flags = SWP_NOACTIVATE | SWP_NOZORDER;
        // SAFETY: Owned window.
        unsafe { SetWindowPos(self.0, None, x, y, 200, 120, flags) }.expect("move");
    }

    /// Fills the window: red up to `split`, blue from there.
    fn paint(&self, split: i32) {
        pump();
        // SAFETY: Owned window; the DC and brushes are released before returning.
        unsafe {
            let dc = GetDC(Some(self.0));
            for (left, right, colour) in [(0, split, 0x0000_00FF), (split, 1000, 0x00FF_0000)] {
                let brush = CreateSolidBrush(COLORREF(colour));
                let area = RECT {
                    left,
                    top: 0,
                    right,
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

fn tick(r: &mut GlassRenderer) -> bool {
    std::thread::sleep(Duration::from_millis(10));
    pump();
    r.render_frame(None).expect("frame")
}

/// Ticks until a grid arrives; also says whether any of the ticks drew.
fn next(r: &mut GlassRenderer) -> (BackdropGrid, bool) {
    let start = Instant::now();
    let mut drew = false;
    loop {
        drew |= tick(r);
        if let Some(grid) = r.take_grid() {
            return (grid, drew);
        }
        assert!(start.elapsed() < Duration::from_secs(5), "no grid");
    }
}

/// Ticks for `ms` and returns the grids that arrive.
fn watch(r: &mut GlassRenderer, ms: u64) -> Vec<BackdropGrid> {
    let start = Instant::now();
    let mut grids = Vec::new();
    while start.elapsed() < Duration::from_millis(ms) {
        tick(r);
        grids.extend(r.take_grid());
    }
    grids
}

/// Asserts that every cell of column `col` is `colour` (RGB).
fn column(grid: &BackdropGrid, col: usize, colour: [u8; 3]) {
    for row in 0..BackdropGrid::ROWS {
        let got = grid.cell(col, row).expect("cell").rgb;
        let near = got
            .iter()
            .zip(colour)
            .all(|(g, c)| (g - f32::from(c) / 255.0).abs() < 0.05);
        assert!(near, "column {col} row {row}: {got:?} is not {colour:?}");
    }
}

/// `left` in the columns before `split`, `right` from there.
fn halves(grid: &BackdropGrid, split: usize, left: [u8; 3], right: [u8; 3]) {
    for col in 0..BackdropGrid::COLS {
        column(grid, col, if col < split { left } else { right });
    }
}

fn bgra(left: [u8; 3], right: [u8; 3]) -> Vec<u8> {
    (0..400 * 200)
        .flat_map(|i| {
            let [r, g, b] = if i % 400 < 200 { left } else { right };
            [b, g, r, 255]
        })
        .collect()
}

fn image(left: [u8; 3], right: [u8; 3]) -> BackdropImage {
    BackdropImage::from_bgra(400, 200, &bgra(left, right)).expect("image")
}

const AREA: BackdropArea = BackdropArea::Screen(ScreenRect::from_xywh(200, 200, 400, 200));

/// A 200 x 120 window over the middle of a red and blue picture.
fn still() -> (Window, GlassRenderer) {
    let window = Window::new(300, 200, (200, 120), true, false);
    let picture = image(RED, BLUE);
    let renderer =
        GlassRenderer::attach_image(window.hwnd(), &picture, AREA, GlassOptions::default())
            .expect("attach");
    (window, renderer)
}

#[test]
fn off_gives_none_and_on_shows_what_is_behind_the_window() {
    let (window, mut r) = still();
    assert!(tick(&mut r));
    assert!(watch(&mut r, 200).is_empty(), "off by default");

    r.set_grid(true);
    let (grid, drew) = next(&mut r);
    assert!(!drew, "turning it on draws nothing");
    halves(&grid, 8, RED, BLUE);
    r.set_grid(true);
    assert!(watch(&mut r, 300).is_empty(), "a second grid at rest");

    // A moved window brings no new picture; past the area the edge repeats.
    for (x, split) in [(350, 4), (250, 12), (100, 16), (500, 0), (300, 8)] {
        window.place(x, 200);
        halves(&next(&mut r).0, split, RED, BLUE);
    }

    r.backdrop_changed();
    halves(&next(&mut r).0, 8, RED, BLUE);
    assert!(watch(&mut r, 300).is_empty(), "a second grid at rest");
}

#[test]
fn a_change_inside_the_pause_still_arrives_and_only_the_newest_is_kept() {
    let (_window, mut r) = still();
    r.set_grid(true);
    next(&mut r);
    // Right after a request: inside the pause.
    r.set_backdrop_image(&image(GREEN, RED), AREA)
        .expect("image");
    tick(&mut r);
    r.set_backdrop_image(&image(BLUE, GREEN), AREA)
        .expect("image");
    tick(&mut r);
    let mut grids = vec![next(&mut r).0];
    grids.extend(watch(&mut r, 300));
    halves(grids.last().expect("grid"), 8, BLUE, GREEN);

    // Not taken: the later one replaces it.
    for (left, right) in [(GREEN, RED), (RED, GREEN)] {
        r.set_backdrop_image(&image(left, right), AREA)
            .expect("image");
        for _ in 0..30 {
            tick(&mut r);
        }
    }
    halves(&r.take_grid().expect("grid"), 8, RED, GREEN);
    assert!(r.take_grid().is_none());
}

#[test]
fn off_drops_the_request_and_the_grid_not_taken() {
    let (_window, mut r) = still();
    // Off with a request under way, and with its grid ready.
    for ticks in [1, 30] {
        r.set_grid(true);
        for _ in 0..ticks {
            tick(&mut r);
        }
        r.set_grid(false);
        assert!(r.take_grid().is_none(), "after {ticks} ticks");
        r.set_backdrop_image(&image(GREEN, RED), AREA)
            .expect("image");
        assert!(watch(&mut r, 200).is_empty());
        r.set_grid(true);
        halves(&next(&mut r).0, 8, GREEN, RED);
        r.set_grid(false);
        r.set_backdrop_image(&image(RED, BLUE), AREA)
            .expect("image");
    }
}

#[test]
fn a_solid_pane_and_held_calm_still_read_the_screen() {
    let (window, mut r) = still();
    r.set_solid_backdrop(Some([0.0, 1.0, 0.0]));
    tick(&mut r);
    r.set_grid(true);
    halves(&next(&mut r).0, 8, RED, BLUE);
    r.set_backdrop_image(&image(BLUE, RED), AREA)
        .expect("image");
    let (grid, drew) = next(&mut r);
    assert!(!drew, "the solid pane draws nothing");
    halves(&grid, 8, BLUE, RED);

    r.set_solid_backdrop(None);
    r.set_calm(CalmParams {
        seconds: 30.0,
        hold: true,
    });
    window.place(350, 200);
    tick(&mut r);
    watch(&mut r, 200);
    r.set_backdrop_image(&image(RED, GREEN), AREA)
        .expect("image");
    halves(&next(&mut r).0, 4, RED, GREEN);
}

#[test]
fn a_failed_read_turns_the_grid_off_for_good_and_the_glass_goes_on() {
    let (_window, mut r) = still();
    r.set_grid(true);
    next(&mut r);
    r.grid.fail(&CaptureError::Unsupported("made up"));
    for _ in 0..2 {
        r.set_grid(true);
        r.backdrop_changed();
        assert!(tick(&mut r), "the glass goes on");
        assert!(watch(&mut r, 200).is_empty());
        r.set_grid(false);
    }
}

#[test]
fn the_apps_context_is_cleared_only_when_a_grid_is_read() {
    let d3d = D3dContext::new().expect("D3D11 device");
    let pixels = bgra(RED, BLUE);
    let desc = D3D11_TEXTURE2D_DESC {
        Width: 400,
        Height: 200,
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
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
        SysMemPitch: 400 * 4,
        SysMemSlicePitch: 0,
    };
    let mut texture = None;
    // SAFETY: `pixels` holds the rows `desc` describes.
    unsafe {
        d3d.device
            .CreateTexture2D(&desc, Some(&init), Some(&mut texture))
    }
    .expect("texture");
    let window = Window::new(300, 200, (200, 120), true, false);
    let mut r = GlassRenderer::attach_texture(
        window.hwnd(),
        &texture.expect("texture"),
        AREA,
        GlassOptions::default(),
    )
    .expect("attach");
    r.set_solid_backdrop(Some([0.0, 1.0, 0.0]));
    r.set_grid(true);
    next(&mut r);

    // A blend state that writes no colour would leave the grid black.
    let mut blend = None;
    // SAFETY: a zeroed descriptor with a zero write mask is valid.
    unsafe {
        d3d.device
            .CreateBlendState(&D3D11_BLEND_DESC::default(), Some(&mut blend))
    }
    .expect("blend");
    let topology = D3D11_PRIMITIVE_TOPOLOGY_POINTLIST;
    // SAFETY: live state objects of this device.
    unsafe {
        d3d.context.OMSetBlendState(blend.as_ref(), None, u32::MAX);
        d3d.context.IASetPrimitiveTopology(topology);
    }
    assert!(watch(&mut r, 200).is_empty());
    // SAFETY: reads one value.
    let kept = unsafe { d3d.context.IAGetPrimitiveTopology() };
    assert_eq!(kept, topology, "cleared without a read");

    r.backdrop_changed();
    halves(&next(&mut r).0, 8, RED, BLUE);
}

#[test]
fn on_the_screen_a_change_arrives_and_our_presents_ask_nothing() {
    // Inside the monitor, then 40 px off its left edge.
    for (x, split, want) in [(900, 60, 8), (-40, 80, 11)] {
        let back = Window::new(x - 40, 460, (200, 160), false, true);
        back.paint(40 + split);
        let glass = Window::new(x, 500, (120, 80), true, true);
        let Ok(mut r) = GlassRenderer::attach(
            glass.hwnd(),
            CaptureConfig::default(),
            GlassOptions::default(),
        ) else {
            eprintln!("SKIPPED: capture unavailable");
            return;
        };
        if !(0..50).any(|_| matches!(r.render_frame(Some(Duration::from_millis(100))), Ok(true))) {
            eprintln!("SKIPPED: no frame drawn");
            return;
        }
        let left = r.last_frame.as_ref().expect("frame").monitor_rect().left;
        if x < 0 && left != 0 {
            eprintln!("SKIPPED: a monitor left of the primary one");
            continue;
        }
        r.set_grid(true);
        // Paint until the capture has taken it in.
        let mut shows = |split_px: i32, col: usize, colour: [u8; 3]| {
            let start = Instant::now();
            let mut last = None;
            loop {
                back.paint(40 + split_px);
                last = watch(&mut r, 250).pop().or(last);
                let seen = last.as_ref().and_then(|g| g.cell(col, 4));
                if seen.is_some_and(|c| (c.rgb[0] - f32::from(colour[0]) / 255.0).abs() < 0.1) {
                    return last.expect("grid");
                }
                assert!(start.elapsed() < Duration::from_secs(5), "{x}: {seen:?}");
            }
        };
        // Column 9 is blue if the visible part were stretched over the whole window.
        let grid = shows(split, want - 2, RED);
        column(&grid, want + 2, BLUE);
        shows(0, want - 2, BLUE);

        // The desktop can change behind the glass at any time, so only the record of our
        // present is checked here; what it filters out is checked without a screen above.
        r.grid.echo = None;
        r.set_cursor(Some([10.0, 10.0]));
        assert!(tick(&mut r), "a present of our own");
        assert!(r.grid.echo.is_some(), "{x}: our present was not recorded");
    }
}

#[test]
fn over_many_ticks_requests_keep_the_pause_and_miss_no_change() {
    let mut state = GridState::default();
    state.set(true);
    let start = Instant::now();
    let (mut ms, mut seed, mut x) = (0u64, 1u64, 0);
    let (mut last, mut unseen, mut asked) = (None::<u64>, true, 0);
    for tick in 0..20_000 {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        let roll = seed >> 33;
        ms += roll % 160;
        let changed = roll % 7 == 0;
        let moved = roll % 23 == 0;
        x += i32::from(moved);
        unseen |= changed || moved;
        let now = start + Duration::from_millis(ms);
        let want = unseen && last.is_none_or(|l| ms - l >= 100);
        let window = ScreenRect::from_xywh(x, 0, 10, 10);
        assert_eq!(state.due(now, window, changed), want, "tick {tick} at {ms}");
        if want {
            state.asked(now);
            (last, unseen) = (Some(ms), false);
            asked += 1;
        }
    }
    assert!(asked > 1000, "{asked}");
}

#[test]
fn a_change_after_a_partial_present_is_still_seen() {
    let window = ScreenRect::from_xywh(300, 300, 100, 80);
    let monitor = ScreenRect::from_xywh(0, 0, 1000, 800);
    let glass = TextureRegion {
        x: 300,
        y: 300,
        width: 100,
        height: 80,
    };
    let halo = DEFAULT_BLUR_HALO_PX;
    let starts = [0, 250, 268, 299, 300, 301, 340, 379, 399, 431];
    let sides = [1, 20, 80, 100, 101, 400];
    let mut cases = 0;
    for x in starts {
        for y in starts {
            for width in sides {
                for height in sides {
                    let change = TextureRegion {
                        x,
                        y,
                        width,
                        height,
                    };
                    // The present that the live path makes for this change, twice in a row
                    // as for a video behind the window.
                    let dirty = Some(&[change][..]);
                    let size = (1000, 800);
                    let partial = union_window_dirty_rect(dirty, window, monitor, size, halo);
                    let near = dirty_regions_intersect_window(dirty, window, monitor, size, halo);
                    let mut state = GridState::default();
                    state.set(true);
                    for _ in 0..3 {
                        state.presented(window, partial);
                        let got =
                            changed_behind(&mut state.echo, dirty, window, monitor, (1000, 800));
                        // A change of exactly the window looks like our present.
                        assert_eq!(got, near && change != glass, "{change:?} {partial:?}");
                    }
                    cases += 1;
                }
            }
        }
    }
    assert_eq!(cases, 10 * 10 * 6 * 6);
}

/// Red, blue, green and white quarters of 200 x 100 texels each.
const QUARTERS: [[u8; 3]; 4] = [RED, BLUE, GREEN, [255, 255, 255]];

fn quarters() -> Vec<u8> {
    (0..400 * 200)
        .flat_map(|i| {
            let [r, g, b] = QUARTERS[usize::from(i % 400 >= 200) + 2 * usize::from(i / 400 >= 100)];
            [b, g, r, 255]
        })
        .collect()
}

#[test]
fn every_cell_shows_its_own_part_of_the_window_at_any_place_and_size() {
    let picture = BackdropImage::from_bgra(400, 200, &quarters()).expect("image");
    let window = Window::new(300, 200, (200, 120), true, false);
    let mut r = GlassRenderer::attach_image(window.hwnd(), &picture, AREA, GlassOptions::default())
        .expect("attach");
    r.set_grid(true);
    next(&mut r);
    // Which half of the area holds all of `from..to`, with the edge repeated outside.
    let half = |from: f32, to: f32, start: f32, len: f32| {
        let (low, high) = (from.max(start), to.min(start + len));
        let middle = start + len / 2.0;
        if to <= middle {
            Some(0)
        } else if from >= middle {
            Some(1)
        } else {
            assert!(low < high);
            None
        }
    };
    let (mut cases, mut cells) = (0, 0);
    for (w, h) in [(200, 120), (64, 36), (333, 191)] {
        for x in [100, 230, 390, 560, 700] {
            for y in [100, 260, 330, 420] {
                let flags = SWP_NOACTIVATE | SWP_NOZORDER;
                // SAFETY: Owned window.
                unsafe { SetWindowPos(window.0, None, x, y, w, h, flags) }.expect("move");
                let grid = next(&mut r).0;
                let (cw, ch) = (w as f32 / 16.0, h as f32 / 9.0);
                for col in 0..16 {
                    for row in 0..9 {
                        let (left, top) = (x as f32 + col as f32 * cw, y as f32 + row as f32 * ch);
                        let (Some(i), Some(j)) = (
                            half(left, left + cw, 200.0, 400.0),
                            half(top, top + ch, 200.0, 200.0),
                        ) else {
                            continue;
                        };
                        let got = grid.cell(col, row).expect("cell").rgb;
                        let want = QUARTERS[i + 2 * j].map(|c| f32::from(c) / 255.0);
                        assert!(
                            got.iter().zip(want).all(|(g, w)| (g - w).abs() < 0.05),
                            "{w}x{h} at {x},{y}, cell {col},{row}: {got:?} is not {want:?}"
                        );
                        cells += 1;
                    }
                }
                cases += 1;
            }
        }
    }
    assert_eq!(cases, 60);
    assert!(cells > 60 * 100, "{cells}");
}

/// A 400 x 200 red and blue texture of `format`.
fn texture(d3d: &D3dContext, format: DXGI_FORMAT) -> ID3D11Texture2D {
    const ONE: u16 = 0x3C00; // 1.0 as a half float
    let pixels: Vec<u8> = (0..400 * 200)
        .flat_map(|i| {
            let left = i % 400 < 200;
            let (r, b) = (u8::from(left), u8::from(!left));
            match format {
                DXGI_FORMAT_R16G16B16A16_FLOAT => [u16::from(r) * ONE, 0, u16::from(b) * ONE, ONE]
                    .iter()
                    .flat_map(|v| v.to_le_bytes())
                    .collect(),
                DXGI_FORMAT_R10G10B10A2_UNORM => {
                    ((u32::from(r) * 1023) | ((u32::from(b) * 1023) << 20) | (3 << 30))
                        .to_le_bytes()
                        .to_vec()
                }
                DXGI_FORMAT_R8G8B8A8_UNORM => vec![r * 255, 0, b * 255, 255],
                _ => vec![b * 255, 0, r * 255, 255],
            }
        })
        .collect();
    let desc = D3D11_TEXTURE2D_DESC {
        Width: 400,
        Height: 200,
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
        SysMemPitch: pixels.len() as u32 / 200,
        SysMemSlicePitch: 0,
    };
    let mut texture = None;
    // SAFETY: `pixels` holds the rows `desc` describes.
    unsafe {
        d3d.device
            .CreateTexture2D(&desc, Some(&init), Some(&mut texture))
    }
    .expect("texture");
    texture.expect("texture")
}

#[test]
fn every_accepted_texture_format_keeps_its_colours() {
    let d3d = D3dContext::new().expect("D3D11 device");
    let window = Window::new(300, 200, (200, 120), true, false);
    for format in [
        DXGI_FORMAT_B8G8R8A8_UNORM,
        DXGI_FORMAT_R8G8B8A8_UNORM,
        DXGI_FORMAT_R10G10B10A2_UNORM,
        DXGI_FORMAT_R16G16B16A16_FLOAT,
    ] {
        let texture = texture(&d3d, format);
        let mut r =
            GlassRenderer::attach_texture(window.hwnd(), &texture, AREA, GlassOptions::default())
                .expect("attach");
        r.set_grid(true);
        halves(&next(&mut r).0, 8, RED, BLUE);
    }
}

/// What the glass last drew.
fn drawn(r: &mut GlassRenderer) -> Vec<u8> {
    for _ in 0..2 {
        r.backdrop_changed();
        assert!(r.render_frame(None).expect("render"));
    }
    // SAFETY: The view is live and views a 2D texture.
    let buffer: ID3D11Texture2D = unsafe {
        r.dcomp
            .backbuffer_rtv()
            .expect("rtv")
            .GetResource()
            .expect("resource")
    }
    .cast()
    .expect("texture");
    let (width, height) = r.dcomp.size();
    let Capture::Still(source) = &r.capture else {
        panic!("a still renderer");
    };
    let whole = crate::types::TextureRegion {
        x: 0,
        y: 0,
        width,
        height,
    };
    source
        .readback_texture_region(&buffer, whole)
        .expect("read")
}

#[test]
fn the_glass_draws_the_same_pixels_with_the_grid_on() {
    let (_window, mut r) = still();
    for (frost, calm, solid) in [
        (0.0, 0.0, None),
        (0.5, 0.0, None),
        (1.0, 0.0, None),
        (0.0, 30.0, None),
        (0.5, 30.0, None),
        (0.5, 0.0, Some([0.0, 1.0, 0.0])),
    ] {
        r.set_grid(false);
        let look = r.options.look;
        r.set_look(LookParams { frost, ..look });
        r.set_calm(CalmParams {
            seconds: calm,
            hold: calm > 0.0,
        });
        r.set_solid_backdrop(solid);
        let off = drawn(&mut r);
        // The first of the two draws reads the grid in the same tick.
        r.set_grid(true);
        let on = drawn(&mut r);
        assert!(off == on, "frost {frost}, calm {calm}, solid {solid:?}");
        assert!(off.iter().any(|&v| v != 0));
    }
}

#[test]
fn a_tick_with_a_request_under_way_leaves_the_apps_context_alone() {
    let (_window, mut r) = still();
    r.set_solid_backdrop(Some([0.0, 1.0, 0.0]));
    r.set_grid(true);
    next(&mut r);
    // As if the GPU were not done with a request.
    r.grid.under_way = true;
    let context = r.capture.context().clone();
    let topology = D3D11_PRIMITIVE_TOPOLOGY_POINTLIST;
    // SAFETY: a live context.
    unsafe { context.IASetPrimitiveTopology(topology) };
    // A new picture behind a solid pane: nothing to draw, only the grid to read.
    r.set_backdrop_image(&image(GREEN, RED), AREA)
        .expect("image");
    assert!(watch(&mut r, 200).is_empty());
    // SAFETY: reads one value.
    let kept = unsafe { context.IAGetPrimitiveTopology() };
    assert_eq!(kept, topology, "cleared without a request");
    // The change is not forgotten.
    r.grid.under_way = false;
    halves(&next(&mut r).0, 8, GREEN, RED);
}
