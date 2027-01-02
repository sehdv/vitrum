//! Watches without a picture to compare with, and watches while the graphics card answers late.
#![allow(warnings, clippy::all)]

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::{JoinHandle, sleep, spawn};
use std::time::{Duration, Instant};

use vitrum::{
    BackdropEventKind, CaptureConfig, GlassOptions, GlassRenderer, Hwnd, LookParams, ToneMode,
    Watch, WatchId, WatchRect,
};
use windows::Win32::Foundation::{COLORREF, HMODULE, HWND, RECT};
use windows::Win32::Graphics::Direct3D::Fxc::D3DCompile;
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP, D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST,
};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::Win32::Graphics::Gdi::{
    CreateSolidBrush, DeleteObject, FillRect, GdiFlush, GetDC, ReleaseDC, ValidateRect,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, DispatchMessageW, MSG, PM_REMOVE, PeekMessageW,
    SW_SHOWNOACTIVATE, ShowWindow, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_POPUP,
};
use windows::core::{PCSTR, s, w};

const W: i32 = 240;
const H: i32 = 160;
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

/// Glass over a window of exactly its size, so that Windows lists a change of that window and a
/// present of the glass as the same rectangle.
struct Scene {
    back: Window,
    glass: Window,
    r: GlassRenderer,
    colour: u32,
}

impl Scene {
    fn new() -> Self {
        let back = Window::new(300, 200, (W, H), false);
        back.paint(&[([0, 0, W, H], GREY)]);
        let glass = Window::new(300, 200, (W, H), true);
        let r = GlassRenderer::attach(glass.hwnd(), CaptureConfig::default(), options(0.5))
            .expect("glass over the captured screen");
        let mut scene = Self {
            back,
            glass,
            r,
            colour: GREY,
        };
        assert!(rests(&mut scene.r, LONG), "never rests after the attach");
        scene
    }

    fn repaint(&mut self, colour: u32) {
        self.colour = colour;
        self.back.paint(&[([0, 0, W, H], colour)]);
    }

    fn take(&mut self, kind: BackdropEventKind) -> usize {
        let events = self.r.take_backdrop_events();
        events.iter().filter(|event| event.kind == kind).count()
    }

    fn wait_still(&mut self, what: &str) {
        let until = Instant::now() + LONG;
        loop {
            tick(&mut self.r);
            if self.take(BackdropEventKind::Still) > 0 {
                break;
            }
            assert!(Instant::now() < until, "no Still, {what}");
        }
    }
}

// ---- A watch that has come to rest before any frame arrived.

/// How a watch starts afresh over a screen that stands still.
#[derive(Debug, Clone, Copy)]
enum Fresh {
    Added,
    OtherRect,
    Resumed,
}

/// What makes the glass present although nothing changes behind it.
#[derive(Debug, Clone, Copy)]
enum Own {
    Redraw,
    Look,
    Solid,
}

fn part(round: u32) -> WatchRect {
    WatchRect {
        x: (round % 2) as f32 * 40.0,
        y: 10.0,
        width: 200.0,
        height: 140.0,
    }
}

fn start(scene: &mut Scene, fresh: Fresh, round: u32) {
    let after = Duration::from_millis(16);
    match fresh {
        Fresh::Added => {
            scene.r.set_watch(WatchId(round), None);
            let watch = Watch::new(WatchRect::ALL, after);
            assert!(scene.r.set_watch(WatchId(round + 1), Some(watch)));
        }
        Fresh::OtherRect => {
            let watch = Watch::new(part(round), after);
            assert!(scene.r.set_watch(WatchId(1), Some(watch)));
        }
        Fresh::Resumed => {
            let watch = Watch::new(WatchRect::ALL, after);
            assert!(scene.r.set_watch(WatchId(1), Some(watch)));
            tick(&mut scene.r);
            scene.r.pause_watches();
            // The window is hidden for a while.
            sleep(Duration::from_millis(30));
        }
    }
    scene.wait_still("after the watch started");
}

fn present(scene: &mut Scene, own: Own, round: u32) {
    match own {
        Own::Redraw => scene.r.backdrop_changed(),
        Own::Look => scene.r.set_options(options(0.3 + round as f32 * 0.01)),
        Own::Solid => {
            let rgb = [0.2, 0.4, round as f32 * 0.05];
            scene.r.set_solid_backdrop(Some(rgb));
        }
    }
}

/// In how many of `rounds` a present of the glass over an unchanged backdrop gives a `Changed`.
fn woken_by_itself(fresh: Fresh, own: Own, rounds: u32) -> u32 {
    let mut scene = Scene::new();
    let mut woken = 0;
    for round in 0..rounds {
        start(&mut scene, fresh, round);
        present(&mut scene, own, round);
        let (mut drawn, mut changed) = (0, 0);
        for _ in 0..25 {
            drawn += u32::from(tick(&mut scene.r));
            changed += scene.take(BackdropEventKind::Changed);
        }
        assert!(drawn > 0, "{fresh:?}, {own:?}: the glass did not present");
        woken += u32::from(changed > 0);
    }
    woken
}

#[test]
fn a_present_of_the_glass_does_not_wake_a_watch_added_over_a_still_screen() {
    let _turn = screen();
    // Other frames on the desktop can hide the fault in a round, and nothing may cause it.
    let woken = woken_by_itself(Fresh::Added, Own::Redraw, 10);
    assert!(
        woken <= 1,
        "nothing changed behind the glass, and it was reported in {woken} of 10 rounds"
    );
}

#[test]
fn a_fresh_watch_hears_changes_but_never_the_presents_of_the_glass() {
    let _turn = screen();
    let mut wrong = Vec::new();
    let mut ran = 0;
    for fresh in [Fresh::Added, Fresh::OtherRect, Fresh::Resumed] {
        for own in [Own::Redraw, Own::Look, Own::Solid] {
            let woken = woken_by_itself(fresh, own, 8);
            if woken > 1 {
                wrong.push(format!(
                    "{fresh:?}, {own:?}: our own present reported in {woken} of 8 rounds"
                ));
            }
            ran += 1;
        }
        // The first change after the start is a real one and comes while the glass draws.
        let mut scene = Scene::new();
        for round in 0..6 {
            start(&mut scene, fresh, round);
            let other = if scene.colour == GREY { WHITE } else { GREY };
            scene.r.backdrop_changed();
            tick(&mut scene.r);
            scene.repaint(other);
            let until = Instant::now() + Duration::from_secs(3);
            let mut heard = false;
            while !heard && Instant::now() < until {
                scene.r.backdrop_changed();
                tick(&mut scene.r);
                heard = scene.take(BackdropEventKind::Changed) > 0;
            }
            if !heard {
                wrong.push(format!("{fresh:?}, round {round}: a real change was lost"));
            }
            ran += 1;
        }
    }
    assert_eq!(ran, 27);
    assert!(
        wrong.is_empty(),
        "{} of {ran}:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}

// ---- A busy graphics card, so that every answer to the glass is late.

/// Another program that keeps the graphics card busy with draws of about 40 ms.
struct Load {
    on: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

fn compile(source: &str, target: PCSTR) -> Vec<u8> {
    let mut code = None;
    // SAFETY: `source` and its length belong together and `code` is a valid out-slot.
    unsafe {
        D3DCompile(
            source.as_ptr().cast(),
            source.len(),
            None,
            None,
            None,
            s!("main"),
            target,
            0,
            0,
            &mut code,
            None,
        )
    }
    .expect("shader");
    let code = code.expect("byte code");
    // SAFETY: the blob owns that many bytes.
    unsafe {
        std::slice::from_raw_parts(code.GetBufferPointer().cast::<u8>(), code.GetBufferSize())
    }
    .to_vec()
}

const LOAD_VS: &str = "float4 main(uint i : SV_VertexID) : SV_Position {
    float2 u = float2((i << 1) & 2, i & 2);
    return float4(u.x * 2 - 1, 1 - u.y * 2, 0, 1); }";
const LOAD_PS: &str = "cbuffer C : register(b0) { uint4 steps; };
    float4 main(float4 p : SV_Position) : SV_Target {
    float x = p.x * 0.001;
    [loop] for (uint i = 0; i < steps.x; i++) x = sin(x + p.y);
    return x; }";

/// Draws until `on` is off and says over `ready` when the draws take as long as wanted.
fn keep_busy(on: &AtomicBool, ready: &AtomicBool) {
    // SAFETY: plain D3D11 calls on a device of this thread, with valid descriptors and out-slots.
    unsafe {
        let (mut device, mut context) = (None, None);
        for kind in [D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP] {
            if device.is_none() {
                let _ = D3D11CreateDevice(
                    None,
                    kind,
                    HMODULE::default(),
                    D3D11_CREATE_DEVICE_FLAG(0),
                    None,
                    D3D11_SDK_VERSION,
                    Some(&mut device),
                    None,
                    Some(&mut context),
                );
            }
        }
        let (device, context) = (device.expect("device"), context.expect("context"));
        let (mut vs, mut ps, mut texture, mut rtv, mut steps) = (None, None, None, None, None);
        device
            .CreateVertexShader(&compile(LOAD_VS, s!("vs_5_0")), None, Some(&mut vs))
            .expect("vertex shader");
        device
            .CreatePixelShader(&compile(LOAD_PS, s!("ps_5_0")), None, Some(&mut ps))
            .expect("pixel shader");
        let desc = D3D11_TEXTURE2D_DESC {
            Width: 1024,
            Height: 1024,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: D3D11_BIND_RENDER_TARGET.0 as u32,
            CPUAccessFlags: 0,
            MiscFlags: 0,
        };
        device
            .CreateTexture2D(&desc, None, Some(&mut texture))
            .expect("texture");
        device
            .CreateRenderTargetView(texture.as_ref().expect("texture"), None, Some(&mut rtv))
            .expect("target");
        let buffer = D3D11_BUFFER_DESC {
            ByteWidth: 16,
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
            ..Default::default()
        };
        device
            .CreateBuffer(&buffer, None, Some(&mut steps))
            .expect("buffer");
        let steps = steps.expect("buffer");
        context.IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
        context.VSSetShader(vs.as_ref(), None);
        context.PSSetShader(ps.as_ref(), None);
        context.PSSetConstantBuffers(0, Some(&[Some(steps.clone())]));
        context.RSSetViewports(Some(&[D3D11_VIEWPORT {
            Width: 1024.0,
            Height: 1024.0,
            MaxDepth: 1.0,
            ..Default::default()
        }]));
        context.OMSetRenderTargets(Some(&[rtv]), None);
        let draw = |count: u32| {
            let values = [count, 0, 0, 0];
            context.UpdateSubresource(&steps, 0, None, values.as_ptr().cast(), 16, 0);
            context.Draw(3, 0);
            let mut done = None;
            let query = D3D11_QUERY_DESC {
                Query: D3D11_QUERY_EVENT,
                MiscFlags: 0,
            };
            device
                .CreateQuery(&query, Some(&mut done))
                .expect("event query");
            let done = done.expect("event query");
            context.End(&done);
            context.Flush();
            done
        };
        let wait = |done: &ID3D11Query| {
            let mut finished = 0i32;
            while finished == 0 {
                context
                    .GetData(done, Some((&raw mut finished).cast()), 4, 0)
                    .expect("event");
                sleep(Duration::from_millis(1));
            }
        };
        // The card changes its clock, so the draws are timed and fitted all the time.
        let mut count = 4.0f64;
        let mut queue = VecDeque::new();
        let mut tuned = 0;
        let mut last = Instant::now();
        while on.load(Ordering::Relaxed) {
            queue.push_back(draw(count as u32));
            if queue.len() <= 3 {
                continue;
            }
            wait(&queue.pop_front().expect("a draw"));
            let took = last.elapsed().as_secs_f64() * 1000.0;
            last = Instant::now();
            // A part of the way at a time: three draws of the old length are still to come.
            count = (count * (45.0 / took).powf(0.25).clamp(0.5, 1.5)).clamp(4.0, 1e6);
            // Counted from the first draw that takes long enough.
            tuned += u32::from(tuned > 0 || took > 35.0);
            if tuned == 30 {
                ready.store(true, Ordering::Relaxed);
            }
        }
    }
}

impl Load {
    fn new() -> Self {
        let on = Arc::new(AtomicBool::new(true));
        let ready = Arc::new(AtomicBool::new(false));
        let (run, tell) = (on.clone(), ready.clone());
        let thread = Some(spawn(move || keep_busy(&run, &tell)));
        let load = Self { on, thread };
        let until = Instant::now() + LONG;
        while !ready.load(Ordering::Relaxed) {
            assert!(Instant::now() < until, "the load never started");
            sleep(Duration::from_millis(5));
        }
        load
    }
}

impl Drop for Load {
    fn drop(&mut self) {
        self.on.store(false, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// What goes on behind the glass while the right half stands still.
#[derive(Debug, Clone, Copy)]
enum Beside {
    /// A video in the left half of a window that is drawn anew as a whole.
    Video,
    /// The same video, and the glass draws in every tick as well.
    VideoAndGlass,
    /// A window that is drawn anew with the same pixels.
    SamePixels,
}

const STILL_AFTER: Duration = Duration::from_millis(100);
/// The mean of the times may be this long; one slow round is no fault.
const SOON: Duration = Duration::from_secs(1);

/// One tick with what goes on `beside`, and the right half in `colour`.
fn step(scene: &mut Scene, beside: Beside, n: u32, colour: u32) {
    let left = match beside {
        Beside::SamePixels => WHITE,
        _ => (n * 0x03_05_07) & 0xFF_FFFF,
    };
    scene
        .back
        .paint(&[([W / 2, 0, W, H], colour), ([0, 0, W / 2, H], left)]);
    if matches!(beside, Beside::VideoAndGlass) {
        scene.r.backdrop_changed();
    }
    tick(&mut scene.r);
}

/// How long a watch on the right half takes to its first `Still`, and to the `Changed` of a real
/// change after it, each at most 5 s.
fn still_and_changed(scene: &mut Scene, beside: Beside, id: u32) -> [Duration; 2] {
    let right = WatchRect {
        x: W as f32 / 2.0,
        y: 0.0,
        width: W as f32 / 2.0,
        height: H as f32,
    };
    let mut n = 1;
    for _ in 0..20 {
        step(scene, beside, n, GREY);
        n += 1;
    }
    assert!(
        scene
            .r
            .set_watch(WatchId(id), Some(Watch::new(right, STILL_AFTER)))
    );
    let most = Duration::from_secs(5);
    let times = [
        (BackdropEventKind::Still, GREY),
        (BackdropEventKind::Changed, WHITE),
    ]
    .map(|(kind, colour)| {
        let start = Instant::now();
        while start.elapsed() < most {
            step(scene, beside, n, colour);
            n += 1;
            if scene.take(kind) > 0 {
                return start.elapsed();
            }
        }
        most
    });
    scene.r.set_watch(WatchId(id), None);
    times
}

#[test]
fn a_still_part_beside_a_video_is_reported_still_on_a_busy_graphics_card() {
    let _turn = screen();
    let mut scene = Scene::new();
    let _load = Load::new();
    let times: Vec<_> = (0..5)
        .map(|id| still_and_changed(&mut scene, Beside::Video, id)[0])
        .collect();
    let mean = times.iter().sum::<Duration>() / 5;
    assert!(
        mean <= SOON,
        "Still after {STILL_AFTER:?} wanted, it took {times:?}"
    );
}

#[test]
fn whatever_goes_on_beside_it_a_still_part_rests_and_its_changes_are_heard_late_or_not() {
    let _turn = screen();
    let mut wrong = Vec::new();
    let mut ran = 0;
    for busy in [false, true] {
        let mut scene = Scene::new();
        let _load = busy.then(Load::new);
        for beside in [Beside::Video, Beside::VideoAndGlass, Beside::SamePixels] {
            let times: Vec<_> = (0..4)
                .map(|id| still_and_changed(&mut scene, beside, id))
                .collect();
            for (which, kind) in ["Still", "Changed"].into_iter().enumerate() {
                let mean = times.iter().map(|time| time[which]).sum::<Duration>() / 4;
                // A change may also be heard because its answer was given up, after one second.
                let most = [SOON, SOON + Duration::from_secs(1)][which];
                if mean > most {
                    let times: Vec<_> = times.iter().map(|time| time[which]).collect();
                    wrong.push(format!(
                        "busy card {busy}, {beside:?}: {kind} took {times:?}"
                    ));
                }
                ran += 1;
            }
        }
    }
    assert_eq!(ran, 12);
    assert!(
        wrong.is_empty(),
        "{} of {ran}:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}

/// An answer that is late may still say that the area moves, so nobody may call it still.
#[test]
fn keeps_a_video_from_being_called_still_on_a_busy_graphics_card() {
    let _turn = screen();
    let mut scene = Scene::new();
    let _load = Load::new();
    let left = WatchRect {
        x: 0.0,
        y: 0.0,
        width: W as f32 / 2.0,
        height: H as f32,
    };
    // Shorter than an answer takes.
    let watch = Watch::new(left, Duration::from_millis(30));
    assert!(scene.r.set_watch(WatchId(1), Some(watch)));
    let start = Instant::now();
    let (mut n, mut stills) = (0, 0);
    while start.elapsed() < Duration::from_secs(8) {
        n += 1;
        step(&mut scene, Beside::Video, n, GREY);
        stills += scene.take(BackdropEventKind::Still);
    }
    // The desktop itself may stand still for a moment under this load; without a look at the
    // open answers it is about 140 times.
    assert!(
        stills <= 20,
        "a video was called still {stills} times in 8 s"
    );
}
