//! A calm glass comes to rest although the capture drops its list of changed areas.

use std::time::{Duration, Instant};

use windows::Win32::Foundation::{COLORREF, HWND, RECT};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_CPU_ACCESS_READ, D3D11_MAP_READ, D3D11_MAPPED_SUBRESOURCE, D3D11_TEXTURE2D_DESC,
    D3D11_USAGE_STAGING, ID3D11Texture2D,
};
use windows::Win32::Graphics::Gdi::{
    CreateSolidBrush, DeleteObject, FillRect, GdiFlush, GetDC, ReleaseDC, ValidateRect,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, DispatchMessageW, MSG, PM_REMOVE, PeekMessageW,
    SW_SHOWNOACTIVATE, ShowWindow, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_POPUP,
};
use windows::core::Interface;

use super::{GlassOptions, GlassRenderer};
use crate::calm::CalmParams;
use crate::look::LookParams;
use crate::types::{CaptureConfig, Hwnd};

const BLACK: u32 = 0;
const WHITE: u32 = 0x00FF_FFFF;
/// The backdrop window reaches this far past the 120x80 glass, beyond the blur margin.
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

    /// Fills the window from `left` on.
    fn paint(&self, left: i32, colour: u32) {
        pump();
        let area = RECT {
            left,
            top: 0,
            right: 1000,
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

/// A glass over its own backdrop window, with a small window far away that is painted three times
/// per tick: two frames then wait in the pool and the capture drops the list.
struct Scene {
    renderer: GlassRenderer,
    back: Window,
    _glass: Window,
    noise: Window,
    ticks: u32,
    unlisted: u32,
}

impl Scene {
    fn new(x: i32, frost: f32) -> Option<Self> {
        let y = 220;
        let (w, h) = (120 + 2 * MARGIN, 80 + 2 * MARGIN);
        let back = Window::new(x - MARGIN, y - MARGIN, w, h, false);
        back.paint(0, BLACK);
        let glass = Window::new(x, y, 120, 80, true);
        let noise = Window::new(x, 60, 20, 20, false);
        let target = Hwnd::new(glass.0.0 as isize).expect("non-null HWND");
        let mut options = GlassOptions::default();
        options.look = LookParams {
            frost,
            ..options.look
        };
        let Ok(mut renderer) = GlassRenderer::attach(target, CaptureConfig::default(), options)
        else {
            eprintln!("SKIPPED: capture unavailable");
            return None;
        };
        let wait = Some(Duration::from_millis(100));
        if !(0..50).any(|_| matches!(renderer.render_frame(wait), Ok(true))) {
            eprintln!("SKIPPED: no frame drawn");
            return None;
        }
        Some(Self {
            renderer,
            back,
            _glass: glass,
            noise,
            ticks: 0,
            unlisted: 0,
        })
    }

    fn tick(&mut self) -> bool {
        for _ in 0..3 {
            self.ticks += 1;
            self.noise
                .paint(0, if self.ticks % 2 == 0 { BLACK } else { WHITE });
            std::thread::sleep(Duration::from_millis(20));
        }
        let drawn = self.renderer.render_frame(None).expect("frame");
        let frame = self.renderer.last_frame.as_ref().expect("frame");
        self.unlisted += u32::from(frame.dirty_regions().is_none());
        drawn
    }

    /// Ticks until 20 in a row draw nothing; returns the history after each drawn one.
    fn rest(&mut self) -> Vec<u16> {
        let start = Instant::now();
        let (mut quiet, mut drawn) = (0, Vec::new());
        while quiet < 20 {
            assert!(start.elapsed() < Duration::from_secs(90), "never rests");
            if self.tick() {
                quiet = 0;
                drawn.extend(self.history());
            } else {
                quiet += 1;
            }
        }
        drawn
    }

    /// Paints the backdrop until the glass draws, then rests.
    fn follow(&mut self, left: i32, colour: u32) -> Vec<u16> {
        let start = Instant::now();
        loop {
            self.back.paint(left, colour);
            if self.tick() {
                break;
            }
            assert!(start.elapsed() < Duration::from_secs(5), "never drawn");
        }
        let mut drawn: Vec<u16> = self.history().into_iter().collect();
        drawn.extend(self.rest());
        drawn
    }

    /// Green in the middle of the calm history; `None` for live glass.
    fn history(&self) -> Option<u16> {
        let r = &self.renderer;
        let view = r.calm_gpu.as_ref()?.shown.clone()?;
        let (device, context) = (r.capture.device(), r.capture.context());
        let mut desc = D3D11_TEXTURE2D_DESC::default();
        let mut staging = None;
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        // SAFETY: a 2D texture of four 16 bit channels, copied to a CPU readable one of its
        // size; the pixel read is inside it.
        unsafe {
            let resource = view.GetResource().expect("resource");
            let texture: ID3D11Texture2D = resource.cast().expect("texture");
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
            let at = (desc.Width / 2) as usize * 8
                + (desc.Height / 2) as usize * mapped.RowPitch as usize;
            let pixel = mapped.pData.cast::<u8>().add(at + 2).cast::<u16>().read();
            context.Unmap(&staging, 0);
            Some(pixel)
        }
    }

    fn set_calm(&mut self, seconds: f32, hold: bool) {
        self.renderer.set_calm(CalmParams { seconds, hold });
    }
}

#[test]
fn calm_glass_rests_and_still_follows_when_frames_have_no_list() {
    for (x, frost) in [(200, 0.0), (480, 0.5)] {
        let Some(mut scene) = Scene::new(x, frost) else {
            return;
        };
        scene.set_calm(0.3, false);
        scene.rest();
        assert!(
            scene.unlisted > 5,
            "the noise drops no list: {}",
            scene.unlisted
        );
        for (colour, end) in [(WHITE, u16::MAX), (BLACK, 0)] {
            let seen = scene.follow(0, colour);
            let between = seen.iter().filter(|&&v| v > 1000 && v < 64_000).count();
            assert!(between >= 2, "in steps: {seen:?}");
            assert_eq!(seen.last(), Some(&end), "{seen:?}");
        }
        // The blur margin is 32 px: its last column counts, the next one does not.
        assert!(!scene.follow(MARGIN + 151, WHITE).is_empty());
        scene.back.paint(MARGIN + 152, BLACK);
        scene.back.paint(MARGIN + 151, WHITE);
        assert!(
            (0..20).all(|_| !scene.tick()),
            "drawn for a change out of reach"
        );
    }
}

#[test]
fn a_held_calm_glass_stays_and_a_change_taken_back_ends_where_it_began() {
    let Some(mut scene) = Scene::new(760, 0.0) else {
        return;
    };
    scene.set_calm(0.3, false);
    scene.rest();
    scene.set_calm(0.3, true);
    scene.rest();
    scene.back.paint(0, WHITE);
    assert!((0..20).all(|_| !scene.tick()), "drawn while held");
    scene.set_calm(0.3, false);
    assert_eq!(scene.rest().last(), Some(&u16::MAX));

    scene.set_calm(2.0, false);
    scene.rest();
    let start = Instant::now();
    scene.back.paint(0, BLACK);
    while !(scene.tick() && scene.history().is_some_and(|v| v < 60_000)) {
        assert!(start.elapsed() < Duration::from_secs(5), "never followed");
    }
    assert!(scene.history().is_some_and(|v| v > 1000), "already there");
    scene.back.paint(0, WHITE);
    assert_eq!(scene.rest().last(), Some(&u16::MAX));
}

#[test]
fn live_glass_rests_under_the_same_noise_and_shows_a_change() {
    let Some(mut scene) = Scene::new(1040, 0.0) else {
        return;
    };
    scene.rest();
    assert!(
        scene.unlisted > 5,
        "the noise drops no list: {}",
        scene.unlisted
    );
    scene.follow(0, WHITE);
}
