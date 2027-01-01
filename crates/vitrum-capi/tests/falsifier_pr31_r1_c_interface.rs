#![allow(warnings, clippy::all)]
//! The C interface on real windows: numbers a C program can send by mistake, refused calls,
//! calls from many threads, and the struct layout a C compiler gives the header.

use std::ffi::c_void;
use std::mem::{offset_of, size_of};
use std::ptr::{null, null_mut};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use vitrum_capi::VitrumResult::{BadSize, BadValue, BadWindow, Null, Ok as Good, UnknownName};
use vitrum_capi::*;

type Handle = *mut c_void;

/// No window has these handles.
const NO_WINDOW: Handle = 0x7FFF_FFF0_usize as Handle;
const PROBE: Handle = 0x7FFF_FFE0_usize as Handle;
const LIMIT: Duration = Duration::from_secs(60);

#[repr(C)]
struct Msg {
    hwnd: Handle,
    message: u32,
    wparam: usize,
    lparam: isize,
    time: u32,
    point: [i32; 2],
}

#[link(name = "user32")]
unsafe extern "system" {
    fn CreateWindowExW(
        ex_style: u32,
        class: *const u16,
        title: *const u16,
        style: u32,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        parent: Handle,
        menu: Handle,
        instance: Handle,
        param: Handle,
    ) -> Handle;
    fn DestroyWindow(hwnd: Handle) -> i32;
    fn PeekMessageW(msg: *mut Msg, hwnd: Handle, first: u32, last: u32, remove: u32) -> i32;
    fn DispatchMessageW(msg: *const Msg) -> isize;
}

/// A small visible popup without a picture of its own, on top and never focused.
struct Window(Handle);

impl Window {
    fn open(slot: i32) -> Self {
        let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
        let ex_style = 0x0020_0000 | 0x0800_0000 | 0x80 | 0x8;
        let hwnd = unsafe {
            CreateWindowExW(
                ex_style,
                class.as_ptr(),
                class.as_ptr(),
                0x8000_0000 | 0x1000_0000,
                40 + 150 * slot,
                320,
                130,
                90,
                null_mut(),
                null_mut(),
                null_mut(),
                null_mut(),
            )
        };
        assert!(!hwnd.is_null(), "create the test window");
        Self(hwnd)
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        unsafe { DestroyWindow(self.0) };
    }
}

fn pump(time: Duration) {
    let end = Instant::now() + time;
    loop {
        let mut msg = Msg {
            hwnd: null_mut(),
            message: 0,
            wparam: 0,
            lparam: 0,
            time: 0,
            point: [0; 2],
        };
        while unsafe { PeekMessageW(&mut msg, null_mut(), 0, 0, 1) } != 0 {
            unsafe { DispatchMessageW(&msg) };
        }
        if Instant::now() >= end {
            break;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
}

struct Engine(*mut VitrumEngine);

// The header allows calls from every thread.
unsafe impl Send for Engine {}
unsafe impl Sync for Engine {}

impl Engine {
    fn start() -> Self {
        let mut out = null_mut();
        assert_eq!(unsafe { vitrum_engine_start(&mut out) }, Good);
        assert!(!out.is_null());
        Self(out)
    }

    fn status(&self, hwnd: Handle) -> VitrumWindowStatus {
        let mut out = VitrumWindowStatus::Recovering;
        assert_eq!(
            unsafe { vitrum_window_status(self.0, hwnd, &mut out) },
            Good
        );
        out
    }

    fn wait(&self, hwnd: Handle, wanted: VitrumWindowStatus, case: &str) {
        let end = Instant::now() + LIMIT;
        while self.status(hwnd) != wanted {
            assert!(
                Instant::now() < end,
                "{case}: {wanted:?} not within {LIMIT:?}, still {:?}",
                self.status(hwnd)
            );
            pump(Duration::from_millis(3));
        }
    }

    /// Returns once the engine has worked through every call made so far. An engine whose
    /// worker died or hangs never gets there.
    fn settle(&self, case: &str) {
        assert_eq!(unsafe { vitrum_attach(self.0, PROBE, null()) }, Good);
        self.wait(PROBE, VitrumWindowStatus::Fallback, case);
        assert_eq!(unsafe { vitrum_detach(self.0, PROBE) }, Good);
        self.wait(PROBE, VitrumWindowStatus::NotAttached, case);
    }

    /// Attaches a visible window and waits for its glass. A busy machine can fail to start the
    /// capture; the engine then says Fallback, and the window is attached again.
    fn show(&self, window: &Window) {
        let end = Instant::now() + LIMIT;
        assert_eq!(unsafe { vitrum_attach(self.0, window.0, null()) }, Good);
        let mut again = 0;
        loop {
            match self.status(window.0) {
                VitrumWindowStatus::Running => break,
                VitrumWindowStatus::Fallback => {
                    again += 1;
                    assert!(again <= 5, "the engine cannot capture on this machine");
                    unsafe { vitrum_detach(self.0, window.0) };
                    pump(Duration::from_secs(1));
                    assert_eq!(unsafe { vitrum_attach(self.0, window.0, null()) }, Good);
                }
                _ => {}
            }
            assert!(Instant::now() < end, "no glass within {LIMIT:?}");
            pump(Duration::from_millis(5));
        }
    }

    /// Frees the engine on another thread and fails if that does not end.
    fn free(self, case: &str) {
        let (done, ended) = mpsc::channel();
        std::thread::spawn(move || {
            let engine = self;
            unsafe { vitrum_engine_free(engine.0) };
            done.send(()).unwrap();
        });
        let end = Instant::now() + LIMIT;
        while ended.try_recv().is_err() {
            assert!(Instant::now() < end, "{case}: the engine never stopped");
            pump(Duration::from_millis(3));
        }
    }
}

fn init<T>(f: unsafe extern "C" fn(*mut T, u32) -> VitrumResult) -> T {
    let mut value = std::mem::MaybeUninit::<T>::uninit();
    assert_eq!(
        unsafe { f(value.as_mut_ptr(), size_of::<T>() as u32) },
        Good
    );
    unsafe { value.assume_init() }
}

/// `start` with the float at byte `at` replaced.
fn with<T: Copy>(start: T, at: usize, value: f32) -> T {
    assert!(at % 4 == 0 && at >= 4 && at + 4 <= size_of::<T>());
    let mut out = start;
    unsafe {
        (&raw mut out)
            .cast::<u8>()
            .add(at)
            .cast::<f32>()
            .write(value)
    };
    out
}

const HOSTILE: [f32; 10] = [
    f32::NAN,
    f32::INFINITY,
    f32::NEG_INFINITY,
    f32::MAX,
    f32::MIN,
    1.0e9,
    -1.0,
    0.0,
    1.0e-40,
    1.0e30,
];

/// Every float of every struct, on a window that is really drawn: each call is accepted, the
/// engine goes on, the window keeps its glass, and the engine still stops.
#[test]
fn keeps_every_float_harmless_on_a_drawn_window() {
    let window = Window::open(0);
    let engine = Engine::start();
    engine.show(&window);
    let (e, h) = (engine.0, window.0);

    let mut look = init(vitrum_look_init);
    look.has_tint_color = 1;
    look.pattern = VitrumPattern::Hammered as u32;
    look.pattern_depth = 0.5;
    let mut shape = init(vitrum_shape_init);
    (shape.width, shape.height) = (100.0, 60.0);
    let mut lens = init(vitrum_lens_init);
    (lens.width, lens.height) = (60.0, 40.0);
    let mut liquid = init(vitrum_liquid_init);
    liquid.has_corner_radii = 1;
    liquid.has_frost_fade = 1;
    liquid.merge_px = 20.0;
    let mut effects = init(vitrum_effects_init);
    (effects.film, effects.caustics, effects.speed) = (0.5, 0.5, 1.0);
    let options = init(vitrum_options_init);

    type Call<'a> = Box<dyn Fn(f32) -> VitrumResult + 'a>;
    let mut calls: Vec<(String, Call)> = Vec::new();
    for at in (4..size_of::<VitrumLook>()).step_by(4) {
        let whole = [
            offset_of!(VitrumLook, has_tint_color),
            offset_of!(VitrumLook, tone),
            offset_of!(VitrumLook, pattern),
        ];
        if !whole.contains(&at) {
            for animate in [0, 1] {
                calls.push((
                    format!("look +{at}, animate {animate}"),
                    Box::new(move |v| unsafe { vitrum_set_look(e, &with(look, at, v), animate) }),
                ));
            }
        }
    }
    for at in (8..size_of::<VitrumShape>()).step_by(4) {
        for kind in 0..3 {
            calls.push((
                format!("shape +{at}, kind {kind}"),
                Box::new(move |v| {
                    let mut shape = with(shape, at, v);
                    shape.kind = kind;
                    let mut options = options;
                    options.shape = &shape;
                    unsafe { vitrum_set_window_options(e, h, &options) }
                }),
            ));
        }
    }
    for at in [
        offset_of!(VitrumOptions, cursor_sheen),
        offset_of!(VitrumOptions, shadow_opacity),
        offset_of!(VitrumOptions, shadow_blur),
        offset_of!(VitrumOptions, shadow_offset_y),
    ] {
        calls.push((
            format!("options +{at}"),
            Box::new(move |v| unsafe { vitrum_set_window_options(e, h, &with(options, at, v)) }),
        ));
    }
    for at in (4..size_of::<VitrumLens>()).step_by(4) {
        for animate in [0, 1] {
            calls.push((
                format!("lens +{at}, animate {animate}"),
                Box::new(move |v| unsafe { vitrum_set_lens(e, h, 3, &with(lens, at, v), animate) }),
            ));
        }
    }
    for at in (4..size_of::<VitrumLiquid>()).step_by(4) {
        let whole = [
            offset_of!(VitrumLiquid, merge_slots),
            offset_of!(VitrumLiquid, has_corner_radii),
            offset_of!(VitrumLiquid, has_frost_fade),
        ];
        if !whole.contains(&at) {
            calls.push((
                format!("liquid +{at}"),
                Box::new(move |v| unsafe { vitrum_set_liquid(e, h, &with(liquid, at, v)) }),
            ));
        }
    }
    for at in (4..size_of::<VitrumEffects>()).step_by(4) {
        if at != offset_of!(VitrumEffects, grain_motion) {
            calls.push((
                format!("effects +{at}"),
                Box::new(move |v| unsafe { vitrum_set_effects(e, h, &with(effects, at, v)) }),
            ));
        }
    }
    calls.push((
        "cursor x".into(),
        Box::new(move |v| unsafe { vitrum_set_cursor(e, h, v, 1.0) }),
    ));
    calls.push((
        "cursor y".into(),
        Box::new(move |v| unsafe { vitrum_set_cursor(e, h, 1.0, v) }),
    ));
    calls.push((
        "vibrancy".into(),
        Box::new(move |v| unsafe { vitrum_set_vibrancy(e, v) }),
    ));
    // look 13 floats twice, shape 6 in 3 kinds, options 4, lens 12 twice, liquid 11, effects 6.
    assert_eq!(calls.len(), 26 + 18 + 4 + 24 + 11 + 6 + 3);

    for (name, call) in &calls {
        for value in HOSTILE {
            assert_eq!(call(value), Good, "{name} = {value:e}");
            // Long enough for a frame with this value.
            pump(Duration::from_millis(20));
        }
        engine.settle(name);
        engine.wait(h, VitrumWindowStatus::Running, name);
    }
    drop(calls);
    engine.free("after every hostile number");
}

/// A call that gives an error changes nothing, and the same call made right does.
#[test]
fn keeps_refused_calls_without_effect() {
    let engine = Engine::start();
    let e = engine.0;
    let good = init(vitrum_options_init);

    let (base_look, base_shape) = (init(vitrum_look_init), init(vitrum_shape_init));
    type Spoil = fn(&mut VitrumOptions, &mut VitrumLook, &mut VitrumShape);
    let cases: [(&str, VitrumResult, Spoil); 9] = [
        ("unknown tone", BadValue, |_, l, _| l.tone = 3),
        ("unknown pattern", BadValue, |_, l, _| l.pattern = 11),
        ("look too large", BadSize, |_, l, _| l.size += 1),
        ("look too small", BadSize, |_, l, _| l.size = 0),
        ("unknown shape kind", BadValue, |_, _, s| s.kind = 3),
        ("shape too small", BadSize, |_, _, s| s.size = 3),
        ("shape too large", BadSize, |_, _, s| s.size = u32::MAX),
        ("unknown quality", BadValue, |o, _, _| o.quality = 3),
        ("options too large", BadSize, |o, _, _| o.size += 1),
    ];
    let window = Window::open(1);
    engine.show(&window);
    let h = window.0;
    for (case, wanted, spoil) in cases {
        let (mut options, mut look, mut shape) = (good, base_look, base_shape);
        spoil(&mut options, &mut look, &mut shape);
        (options.look, options.shape) = (&look, &shape);
        unsafe {
            let attach = vitrum_attach_with(e, NO_WINDOW, &options);
            assert_eq!(attach, wanted, "{case}");
            let change = vitrum_set_window_options(e, h, &options);
            assert_eq!(change, wanted, "{case}, change");
            let again = vitrum_attach_with(e, h, &options);
            assert_eq!(again, wanted, "{case}, attach again");
        }
        engine.settle(case);
        let status = engine.status(NO_WINDOW);
        assert_eq!(status, VitrumWindowStatus::NotAttached, "{case}");
        engine.wait(h, VitrumWindowStatus::Running, case);
    }

    let lens = init(vitrum_lens_init);
    unsafe {
        assert_eq!(vitrum_attach(e, NO_WINDOW, c"glass".as_ptr()), UnknownName);
        assert_eq!(vitrum_attach_with(e, NO_WINDOW, null()), Null);
        assert_eq!(vitrum_attach_with(e, null_mut(), &good), BadWindow);
        for slot in [16, 17, 32, u32::MAX] {
            assert_eq!(vitrum_set_lens(e, h, slot, &lens, 0), BadValue, "{slot}");
            assert_eq!(vitrum_set_lens(e, h, slot, null(), 1), BadValue, "{slot}");
        }
        assert_eq!(vitrum_set_lens(e, h, 15, &lens, 0), Good);
        assert_eq!(vitrum_attach(e, h, c"glass".as_ptr()), UnknownName);
    }
    engine.settle("refused attach");
    let status = engine.status(NO_WINDOW);
    assert_eq!(status, VitrumWindowStatus::NotAttached, "refused attach");
    engine.wait(h, VitrumWindowStatus::Running, "glass is kept");

    // The control: this handle does show its state once a call is accepted.
    assert_eq!(unsafe { vitrum_attach_with(e, NO_WINDOW, &good) }, Good);
    engine.wait(NO_WINDOW, VitrumWindowStatus::Fallback, "accepted attach");
    engine.free("after refused calls");
}

/// Every call from many threads at once, on shared and own windows, ends in the state the last
/// calls ask for, and the engine still stops with calls waiting.
#[test]
fn keeps_working_when_every_call_comes_from_many_threads() {
    const THREADS: usize = 8;
    let window = Window::open(2);
    for round in 0..3 {
        let engine = Engine::start();
        engine.show(&window);
        let shared = window.0 as usize;
        let calls: usize = std::thread::scope(|scope| {
            let workers: Vec<_> = (0..THREADS)
                .map(|thread| {
                    let engine = &engine;
                    scope.spawn(move || {
                        let e = engine.0;
                        let own = (0x7FFE_0000 + thread * 16) as Handle;
                        let (look, lens) = (init(vitrum_look_init), init(vitrum_lens_init));
                        let (liquid, effects) =
                            (init(vitrum_liquid_init), init(vitrum_effects_init));
                        let options = init(vitrum_options_init);
                        let mut calls = 0;
                        for i in 0..60_u32 {
                            for h in [shared as Handle, own] {
                                let results = unsafe {
                                    [
                                        vitrum_set_look(e, &look, i % 2),
                                        vitrum_set_lens(e, h, i % 16, &lens, i % 2),
                                        vitrum_set_lens(e, h, i % 16, null(), i % 2),
                                        vitrum_set_liquid(e, h, &liquid),
                                        vitrum_set_effects(e, h, &effects),
                                        vitrum_set_window_options(e, h, &options),
                                        vitrum_set_cursor(e, h, i as f32, 1.0),
                                        vitrum_clear_cursor(e, h),
                                        vitrum_set_vibrancy(e, 0.5),
                                    ]
                                };
                                assert_eq!(results, [Good; 9], "thread {thread}, {i}");
                                calls += results.len();
                            }
                            assert_eq!(unsafe { vitrum_attach_with(e, own, &options) }, Good);
                        }
                        if thread % 2 == 0 {
                            assert_eq!(unsafe { vitrum_detach(e, own) }, Good);
                        }
                        calls
                    })
                })
                .collect();
            workers.into_iter().map(|w| w.join().unwrap()).sum()
        });
        assert_eq!(calls, THREADS * 60 * 2 * 9);
        engine.settle("after the threads");
        for thread in 0..THREADS {
            let own = (0x7FFE_0000 + thread * 16) as Handle;
            let wanted = if thread % 2 == 0 {
                VitrumWindowStatus::NotAttached
            } else {
                VitrumWindowStatus::Fallback
            };
            assert_eq!(engine.status(own), wanted, "round {round}, thread {thread}");
        }
        engine.wait(window.0, VitrumWindowStatus::Running, "the shared window");
        // Calls still waiting when the engine is freed.
        let look = init(vitrum_look_init);
        for i in 0..2000 {
            assert_eq!(unsafe { vitrum_set_look(engine.0, &look, i % 2) }, Good);
        }
        engine.free("with calls waiting");
    }
}

/// The offsets a C compiler for x64 gives the structs of `include/vitrum.h`, so that programs
/// built today still fit tomorrow's library.
#[test]
fn keeps_the_layout_a_c_compiler_gives_the_header() {
    assert_eq!(size_of::<usize>(), 8, "the numbers below are for x64");
    let look = [
        offset_of!(VitrumLook, size),
        offset_of!(VitrumLook, frost),
        offset_of!(VitrumLook, tint),
        offset_of!(VitrumLook, refraction),
        offset_of!(VitrumLook, dispersion),
        offset_of!(VitrumLook, saturation),
        offset_of!(VitrumLook, rim_light),
        offset_of!(VitrumLook, grain),
        offset_of!(VitrumLook, has_tint_color),
        offset_of!(VitrumLook, tint_color),
        offset_of!(VitrumLook, tone),
        offset_of!(VitrumLook, pattern),
        offset_of!(VitrumLook, pattern_scale),
        offset_of!(VitrumLook, pattern_depth),
        offset_of!(VitrumLook, pattern_angle),
        size_of::<VitrumLook>(),
    ];
    assert_eq!(
        look,
        [0, 4, 8, 12, 16, 20, 24, 28, 32, 36, 48, 52, 56, 60, 64, 68]
    );
    let shape = [
        offset_of!(VitrumShape, size),
        offset_of!(VitrumShape, kind),
        offset_of!(VitrumShape, x),
        offset_of!(VitrumShape, y),
        offset_of!(VitrumShape, width),
        offset_of!(VitrumShape, height),
        offset_of!(VitrumShape, corner_radius),
        offset_of!(VitrumShape, squircle_power),
        size_of::<VitrumShape>(),
    ];
    assert_eq!(shape, [0, 4, 8, 12, 16, 20, 24, 28, 32]);
    let lens = [
        offset_of!(VitrumLens, size),
        offset_of!(VitrumLens, x),
        offset_of!(VitrumLens, y),
        offset_of!(VitrumLens, width),
        offset_of!(VitrumLens, height),
        offset_of!(VitrumLens, corner_radius),
        offset_of!(VitrumLens, opacity),
        offset_of!(VitrumLens, refraction_boost),
        offset_of!(VitrumLens, rim_boost),
        offset_of!(VitrumLens, tint_rgba),
        size_of::<VitrumLens>(),
    ];
    assert_eq!(lens, [0, 4, 8, 12, 16, 20, 24, 28, 32, 36, 52]);
    let options = [
        offset_of!(VitrumOptions, size),
        offset_of!(VitrumOptions, cursor_sheen),
        offset_of!(VitrumOptions, look),
        offset_of!(VitrumOptions, shape),
        offset_of!(VitrumOptions, shadow_opacity),
        offset_of!(VitrumOptions, shadow_blur),
        offset_of!(VitrumOptions, shadow_offset_y),
        offset_of!(VitrumOptions, quality),
        size_of::<VitrumOptions>(),
    ];
    assert_eq!(options, [0, 4, 8, 16, 24, 28, 32, 36, 40]);
    let liquid = [
        offset_of!(VitrumLiquid, size),
        offset_of!(VitrumLiquid, merge_px),
        offset_of!(VitrumLiquid, merge_slots),
        offset_of!(VitrumLiquid, lens_corner_power),
        offset_of!(VitrumLiquid, has_corner_radii),
        offset_of!(VitrumLiquid, corner_radii),
        offset_of!(VitrumLiquid, has_frost_fade),
        offset_of!(VitrumLiquid, frost_start),
        offset_of!(VitrumLiquid, frost_end),
        offset_of!(VitrumLiquid, presence),
        size_of::<VitrumLiquid>(),
    ];
    assert_eq!(liquid, [0, 4, 8, 12, 16, 20, 36, 40, 48, 56, 60]);
    let effects = [
        offset_of!(VitrumEffects, size),
        offset_of!(VitrumEffects, film),
        offset_of!(VitrumEffects, film_nm),
        offset_of!(VitrumEffects, film_variation),
        offset_of!(VitrumEffects, caustics),
        offset_of!(VitrumEffects, caustic_scale_px),
        offset_of!(VitrumEffects, grain_motion),
        offset_of!(VitrumEffects, speed),
        size_of::<VitrumEffects>(),
    ];
    assert_eq!(effects, [0, 4, 8, 12, 16, 20, 24, 28, 32]);
    assert_eq!(size_of::<VitrumResult>(), 4);
    assert_eq!(size_of::<VitrumWindowStatus>(), 4);
}
