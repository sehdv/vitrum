#![allow(warnings, clippy::all)]
//! A glass window over a screen that does not change, through the public API: each change of its
//! own draws at once, and a pixel that changes behind it afterwards is drawn too. Real windows
//! over a still window of the test's own.

use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread::sleep;
use std::time::{Duration, Instant};

use vitrum::{
    CaptureConfig, GlassEffects, GlassOptions, GlassPreset, GlassRenderer, Hwnd, LensSpec,
    LiquidParams,
};
use windows::Win32::Foundation::{COLORREF, HWND, RECT};
use windows::Win32::Graphics::Gdi::{
    CreateSolidBrush, DeleteObject, FillRect, GdiFlush, GetDC, ReleaseDC,
};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, DispatchMessageW, MSG, PM_REMOVE, PeekMessageW,
    SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOZORDER, SetWindowPos, ShowWindow, WINDOW_EX_STYLE,
    WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};
use windows_core::w;

/// The still window: left, top, width, height on the primary monitor.
const STILL: (i32, i32, i32, i32) = (360, 200, 640, 520);
/// The first pane, from the still window's corner.
const PANE: (i32, i32, i32, i32) = (240, 190, 140, 120);
/// A frame that changes is drawn long before this, also on a slow machine.
const DRAWN: Duration = Duration::from_secs(10);
/// A pause of `QUIET` counts as rest. A slow graphics card may never give one, which only makes
/// the checks that follow weaker, so the wait ends after `REST`.
const REST: Duration = Duration::from_secs(6);
const QUIET: Duration = Duration::from_millis(500);

fn screen() -> MutexGuard<'static, ()> {
    static SCREEN: Mutex<()> = Mutex::new(());
    let turn = SCREEN.lock().unwrap_or_else(PoisonError::into_inner);
    // The apartment must outlive this thread: the capture classes are cached for the process.
    static APARTMENT: std::sync::Once = std::sync::Once::new();
    APARTMENT.call_once(|| {
        let (ready, started) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }
                .ok()
                .expect("apartment");
            ready.send(()).expect("the test waits");
            loop {
                std::thread::park();
            }
        });
        started.recv().expect("apartment");
    });
    turn
}

struct Window(HWND);

impl Window {
    fn open((x, y, w, h): (i32, i32, i32, i32), extra: WINDOW_EX_STYLE) -> Self {
        unsafe {
            SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let hwnd = CreateWindowExW(
                extra | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                w!("STATIC"),
                w!("vitrum-falsifier-pr27"),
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
            .expect("create the test window");
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            Self(hwnd)
        }
    }

    fn place(&self, (x, y, w, h): (i32, i32, i32, i32)) {
        unsafe {
            SetWindowPos(
                self.0,
                None,
                STILL.0 + x,
                STILL.1 + y,
                w,
                h,
                SWP_NOACTIVATE | SWP_NOZORDER,
            )
        }
        .expect("move the window");
        pump();
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        let _ = unsafe { DestroyWindow(self.0) };
    }
}

fn pump() {
    let mut msg = MSG::default();
    while unsafe { PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE) }.as_bool() {
        unsafe { DispatchMessageW(&msg) };
    }
}

fn paint(window: &Window, (x, y, w, h): (i32, i32, i32, i32), color: u32) {
    pump();
    let rect = RECT {
        left: x,
        top: y,
        right: x + w,
        bottom: y + h,
    };
    unsafe {
        let dc = GetDC(Some(window.0));
        let brush = CreateSolidBrush(COLORREF(color));
        FillRect(dc, &rect, brush);
        let _ = DeleteObject(brush.into());
        ReleaseDC(Some(window.0), dc);
        let _ = GdiFlush();
    }
}

struct Pane {
    renderer: GlassRenderer,
    window: Window,
}

struct Scene {
    panes: Vec<Pane>,
    still: Window,
    colors: u32,
}

impl Scene {
    fn new(panes: &[(i32, i32, i32, i32)]) -> Self {
        let still = Window::open(STILL, WINDOW_EX_STYLE(0));
        paint(&still, (0, 0, STILL.2, STILL.3), 0x0080_8080);
        let panes = panes
            .iter()
            .map(|&(x, y, w, h)| {
                let at = (STILL.0 + x, STILL.1 + y, w, h);
                let window = Window::open(at, WS_EX_NOREDIRECTIONBITMAP);
                pump();
                let hwnd = Hwnd::new(window.0.0 as isize).expect("non-null window");
                let config = CaptureConfig::default();
                let renderer = GlassRenderer::attach(hwnd, config, GlassOptions::default())
                    .expect("this test needs a Windows that can capture");
                Pane { renderer, window }
            })
            .collect();
        let mut scene = Self {
            panes,
            still,
            colors: 0,
        };
        scene.drawn("first frame", |seen| !seen.contains(&false));
        scene
    }

    /// One turn of an app's loop: which panes presented.
    fn step(&mut self) -> Vec<bool> {
        pump();
        let drawn = self
            .panes
            .iter_mut()
            .map(|pane| {
                pane.renderer
                    .render_frame(Some(Duration::from_secs(5)))
                    .expect("render_frame")
            })
            .collect();
        sleep(Duration::from_millis(8));
        drawn
    }

    /// Waits until the panes that presented from now on are `enough`.
    fn drawn(&mut self, case: &str, enough: impl Fn(&[bool]) -> bool) {
        let start = Instant::now();
        let mut seen = vec![false; self.panes.len()];
        while !enough(&seen) {
            assert!(
                start.elapsed() < DRAWN,
                "{case}: not drawn in {DRAWN:?}; panes that were: {seen:?}"
            );
            for (seen, drawn) in seen.iter_mut().zip(self.step()) {
                *seen |= drawn;
            }
        }
    }

    /// Lets the frames of our own presents pass.
    fn settle(&mut self) {
        let start = Instant::now();
        let mut last = Instant::now();
        while last.elapsed() < QUIET && start.elapsed() < REST {
            if self.step().contains(&true) {
                last = Instant::now();
            }
        }
    }

    /// Paints a part of the still window in a colour it did not have yet.
    fn change(&mut self, area: (i32, i32, i32, i32)) {
        self.colors += 1;
        let color = self.colors.wrapping_mul(0x003F_1F07) & 0x00FF_FFFF;
        paint(&self.still, area, color);
    }

    /// The very next `render_frame` must draw: nothing behind the pane changed.
    fn own_change(&mut self, case: &str) {
        pump();
        let drawn = self.panes[0]
            .renderer
            .render_frame(None)
            .expect("render_frame");
        assert!(drawn, "{case}: not drawn at once");
        self.settle();
        assert!(!self.panes[0].renderer.is_animating(), "{case}: moving");
    }
}

/// Every setting, place and size draws at once over an unchanged screen, and a
/// pixel changed behind the pane afterwards is compared with the new picture, not an old one.
#[test]
fn keeps_every_change_of_the_pane_drawn_over_a_still_screen() {
    let _turn = screen();
    let mut scene = Scene::new(&[PANE]);
    scene.settle();
    let (x, y, w, h) = PANE;
    fn liquid(pane: &mut Pane, presence: f32, corner_radii: Option<[f32; 4]>) {
        pane.renderer.set_liquid(LiquidParams {
            presence,
            corner_radii,
            ..LiquidParams::default()
        });
    }
    type Change = Box<dyn Fn(&mut Pane)>;
    fn case(name: &'static str, change: impl Fn(&mut Pane) + 'static) -> (&'static str, Change) {
        (name, Box::new(change))
    }
    let lens = |x, y| Some(LensSpec::capsule(x, y, 60.0, 30.0));
    let (lens_a, lens_b) = (lens(20.0, 20.0), lens(40.0, 50.0));
    let pearl = GlassEffects {
        speed: 0.0,
        grain_motion: false,
        ..GlassEffects::PEARL
    };
    let sheen = GlassOptions {
        cursor_sheen: 0.9,
        ..GlassOptions::default()
    };
    let cases = vec![
        case("look", |p| p.renderer.set_preset(GlassPreset::Frosted)),
        case("options", move |p| p.renderer.set_options(sheen)),
        case("lens", move |p| p.renderer.set_lens(0, lens_a)),
        case("lens jumps", move |p| {
            p.renderer.set_lens_snapped(0, lens_b)
        }),
        case("lens goes", |p| p.renderer.set_lens(0, None)),
        case("still effect", move |p| p.renderer.set_effects(pearl)),
        case("corners", |p| liquid(p, 1.0, Some([4.0, 30.0, 4.0, 30.0]))),
        case("presence", |p| liquid(p, 0.5, None)),
        case("cursor", |p| p.renderer.set_cursor(Some([30.0, 30.0]))),
        case("luma", |p| p.renderer.set_backdrop_luma(0.9)),
        case("solid", |p| {
            p.renderer.set_solid_backdrop(Some([0.2, 0.4, 0.6]))
        }),
        case("other solid", |p| {
            p.renderer.set_solid_backdrop(Some([0.2, 0.4, 0.7]))
        }),
        case("screen again", |p| p.renderer.set_solid_backdrop(None)),
        case("one right", move |p| p.window.place((x + 1, y, w, h))),
        case("back again", move |p| p.window.place((x, y, w, h))),
        case("one lower", move |p| p.window.place((x, y + 1, w, h))),
        case("wider", move |p| p.window.place((x, y + 1, w + 1, h))),
        case("less high", move |p| p.window.place((x, y, w + 1, h - 1))),
        case("far", move |p| p.window.place((60, 60, w, h))),
        case("home", move |p| p.window.place((x, y, w, h))),
        case("backdrop_changed", |p| p.renderer.backdrop_changed()),
    ];
    assert_eq!(cases.len(), 21);
    for (case, change) in &cases {
        change(&mut scene.panes[0]);
        scene.own_change(case);
        let (left, top) = if *case == "far" { (60, 60) } else { (x, y) };
        scene.change((left + 5, top + 5, 1, 1));
        let name = format!("one pixel after {case}");
        // A solid pane does not show the screen, so it must not draw for it.
        if case.contains("solid") {
            let end = Instant::now() + Duration::from_secs(1);
            while Instant::now() < end {
                assert_eq!(scene.step(), [false], "{name}");
            }
        } else {
            scene.drawn(&name, |seen| seen[0]);
            scene.settle();
        }
    }
}
