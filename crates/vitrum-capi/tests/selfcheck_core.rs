//! The C interface, called as C would call it.

use std::ffi::{CStr, CString, c_char, c_void};
use std::ptr::{null, null_mut};
use std::time::{Duration, Instant};

use vitrum::{GlassPreset, LookParams, PresetRegistry};
use vitrum_capi::VitrumResult::{BadWindow, Null, Ok as Good, UnknownName};
use vitrum_capi::*;

/// No window has this handle.
const NO_WINDOW: *mut c_void = 0x7FFF_FFF0_usize as *mut c_void;

struct Engine(*mut VitrumEngine);

impl Engine {
    fn start() -> Self {
        let mut out = null_mut();
        // SAFETY: `out` is a live local pointer.
        assert_eq!(unsafe { vitrum_engine_start(&mut out) }, Good);
        assert!(!out.is_null());
        Self(out)
    }

    fn status(&self, hwnd: *mut c_void) -> VitrumWindowStatus {
        let mut out = VitrumWindowStatus::Running;
        // SAFETY: the engine is live and `out` is a local.
        assert_eq!(
            unsafe { vitrum_window_status(self.0, hwnd, &mut out) },
            Good
        );
        out
    }

    fn wait_for(&self, hwnd: *mut c_void, wanted: VitrumWindowStatus) {
        let end = Instant::now() + Duration::from_secs(30);
        while self.status(hwnd) != wanted {
            assert!(Instant::now() < end, "status never became {wanted:?}");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn attach(&self, hwnd: *mut c_void, preset: *const c_char) -> VitrumResult {
        // SAFETY: the engine is live; `preset` is null or ends in 0.
        unsafe { vitrum_attach(self.0, hwnd, preset) }
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        // SAFETY: made by `vitrum_engine_start` and freed once.
        unsafe { vitrum_engine_free(self.0) }
    }
}

#[test]
fn the_numbers_are_fixed() {
    assert_eq!(vitrum_abi_version(), 1);
    let results = [
        Good,
        Null,
        BadWindow,
        UnknownName,
        VitrumResult::BadSize,
        VitrumResult::BadValue,
        VitrumResult::Panic,
    ];
    assert_eq!(results.map(|r| r as i32), [0, 1, 2, 3, 4, 5, 6]);
    let statuses = [
        VitrumWindowStatus::NotAttached,
        VitrumWindowStatus::Running,
        VitrumWindowStatus::Paused,
        VitrumWindowStatus::Recovering,
        VitrumWindowStatus::Fallback,
    ];
    assert_eq!(statuses.map(|s| s as i32), [0, 1, 2, 3, 4]);
}

#[test]
fn preset_names_match_the_presets_in_order() {
    let registry = PresetRegistry::with_builtins();
    assert_eq!(vitrum_preset_count() as usize, GlassPreset::ALL.len());
    for (i, preset) in GlassPreset::ALL.into_iter().enumerate() {
        let ptr = vitrum_preset_name(i as u32);
        assert!(!ptr.is_null(), "no name for {preset:?}");
        assert_eq!(ptr, vitrum_preset_name(i as u32), "text is static");
        // SAFETY: a non-null name is static text ending in 0.
        let name = unsafe { CStr::from_ptr(ptr) }.to_str().unwrap();
        assert_eq!(registry.get(name), Some(LookParams::from_preset(preset)));
    }
    for i in [vitrum_preset_count(), u32::MAX] {
        assert!(vitrum_preset_name(i).is_null());
    }
}

#[test]
fn attach_takes_preset_names_in_any_case_and_refuses_the_rest() {
    let engine = Engine::start();
    assert_eq!(engine.attach(NO_WINDOW, null()), Good);
    for i in 0..vitrum_preset_count() {
        // SAFETY: the name is static text ending in 0.
        let name = unsafe { CStr::from_ptr(vitrum_preset_name(i)) };
        let loud = format!("  {}\t", name.to_str().unwrap().to_uppercase());
        for text in [name.to_owned(), CString::new(loud).unwrap()] {
            assert_eq!(engine.attach(NO_WINDOW, text.as_ptr()), Good, "{text:?}");
        }
    }

    let fresh = Engine::start();
    for bad in [
        c"",
        c"  ",
        c"nope",
        c"lightfrost",
        c"liquid2",
        c"\xff\xfe",
        c"liquid\xff",
    ] {
        assert_eq!(
            fresh.attach(NO_WINDOW, bad.as_ptr()),
            UnknownName,
            "{bad:?}"
        );
    }
    // Commands run in order: once a later window has a status, an earlier attach would too.
    let other = 0x7FFF_FFE0_usize as *mut c_void;
    assert_eq!(fresh.attach(other, null()), Good);
    fresh.wait_for(other, VitrumWindowStatus::Fallback);
    assert_eq!(fresh.status(NO_WINDOW), VitrumWindowStatus::NotAttached);
}

#[test]
fn a_window_that_does_not_exist_falls_back_until_detached() {
    let engine = Engine::start();
    for hwnd in [NO_WINDOW, usize::MAX as *mut c_void] {
        assert_eq!(engine.status(hwnd), VitrumWindowStatus::NotAttached);
        assert_eq!(engine.attach(hwnd, c"frosted".as_ptr()), Good);
        engine.wait_for(hwnd, VitrumWindowStatus::Fallback);
        // SAFETY: the engine is live.
        assert_eq!(unsafe { vitrum_detach(engine.0, hwnd) }, Good);
        engine.wait_for(hwnd, VitrumWindowStatus::NotAttached);
    }
}

/// Every call that takes an engine and a window, as (name, result).
fn window_calls(e: *mut VitrumEngine, h: *mut c_void) -> [(&'static str, VitrumResult); 5] {
    let mut out = VitrumWindowStatus::Paused;
    // SAFETY: `e` is null or a live engine; the other pointers are locals or static.
    let calls = unsafe {
        [
            ("attach", vitrum_attach(e, h, c"liquid".as_ptr())),
            ("detach", vitrum_detach(e, h)),
            ("set_cursor", vitrum_set_cursor(e, h, 1.0, 2.0)),
            ("clear_cursor", vitrum_clear_cursor(e, h)),
            ("window_status", vitrum_window_status(e, h, &mut out)),
        ]
    };
    if calls[4].1 != Good {
        assert_eq!(out, VitrumWindowStatus::Paused, "out was written on error");
    }
    calls
}

#[test]
fn null_pointers_and_window_zero_are_refused() {
    let engine = Engine::start();
    for (hwnd, what) in [(NO_WINDOW, "window"), (null_mut(), "no window")] {
        for (name, result) in window_calls(null_mut(), hwnd) {
            assert_eq!(result, Null, "{name}, {what}");
        }
    }
    for (name, result) in window_calls(engine.0, null_mut()) {
        assert_eq!(result, BadWindow, "{name}");
    }
    // SAFETY: null is allowed everywhere here; the engine is live.
    unsafe {
        assert_eq!(vitrum_engine_start(null_mut()), Null);
        assert_eq!(vitrum_window_status(engine.0, NO_WINDOW, null_mut()), Null);
        assert_eq!(vitrum_set_vibrancy(null_mut(), 0.5), Null);
        vitrum_engine_free(null_mut());
    }
    for (name, result) in window_calls(engine.0, NO_WINDOW) {
        assert_eq!(result, Good, "{name} after the errors");
    }
}

#[test]
fn any_number_and_any_thread_are_accepted() {
    struct Shared(*mut VitrumEngine);
    // SAFETY: the interface allows calls from every thread.
    unsafe impl Sync for Shared {}

    let engine = Engine::start();
    let shared = Shared(engine.0);
    std::thread::scope(|scope| {
        for _ in 0..4 {
            let shared = &shared;
            scope.spawn(move || {
                for v in [0.0, 0.5, -1.0, 2.0, f32::NAN, f32::INFINITY, f32::MIN] {
                    // SAFETY: the engine outlives the scope.
                    unsafe {
                        assert_eq!(vitrum_set_vibrancy(shared.0, v), Good);
                        assert_eq!(vitrum_set_cursor(shared.0, NO_WINDOW, v, v), Good);
                    }
                }
                for (name, result) in window_calls(shared.0, NO_WINDOW) {
                    assert_eq!(result, Good, "{name}");
                }
            });
        }
    });
    drop(engine);
    for _ in 0..3 {
        drop(Engine::start());
    }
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
        parent: *mut c_void,
        menu: *mut c_void,
        instance: *mut c_void,
        param: *mut c_void,
    ) -> *mut c_void;
    fn DestroyWindow(hwnd: *mut c_void) -> i32;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn LoadLibraryW(name: *const u16) -> *mut c_void;
    fn GetProcAddress(module: *mut c_void, name: *const c_char) -> *const c_void;
}

fn wide(text: &std::ffi::OsStr) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    text.encode_wide().chain([0]).collect()
}

/// Near misses of every preset name. `PresetRegistry` says which of them are names.
#[test]
fn attach_accepts_exactly_the_names_the_registry_knows() {
    let registry = PresetRegistry::with_builtins();
    let engine = Engine::start();
    let (mut accepted, mut refused) = (0, 0);
    let spaces = [
        " ", "\t", "\r\n", "\x0b", "\x0c", "\u{a0}", "\u{3000}", "\u{feff}", "\u{200b}",
    ];
    for name in registry.names() {
        let mut texts = vec![
            name.to_owned(),
            name.to_uppercase(),
            name[..1].to_uppercase() + &name[1..],
            format!("x{name}"),
            format!("{name}x"),
            format!("{name}_"),
            format!("{name}{name}"),
            format!("{name},{name}"),
            format!("\"{name}\""),
            format!("{} {}", &name[..2], &name[2..]),
            name[1..].to_owned(),
            name[..name.len() - 1].to_owned(),
            name.replace('_', ""),
            name.replace('_', "-"),
            name.replace('_', " "),
            name.replace('k', "\u{212a}").replace('s', "\u{17f}"),
        ];
        for space in spaces {
            texts.push(format!("{space}{name}"));
            texts.push(format!("{name}{space}"));
            texts.push(format!("{space}{space}{name}{space}"));
        }
        for text in texts {
            let wanted = if registry.get(&text).is_some() {
                accepted += 1;
                Good
            } else {
                refused += 1;
                UnknownName
            };
            let c_text = CString::new(text.as_str()).unwrap();
            assert_eq!(
                engine.attach(NO_WINDOW, c_text.as_ptr()),
                wanted,
                "{text:?}"
            );
        }
    }
    assert_eq!(accepted + refused, 23 * (16 + 3 * spaces.len()));
    assert!(accepted > 23 * 10 && refused > 23 * 10);
    let long = CString::new("liquid".repeat(200_000)).unwrap();
    assert_eq!(engine.attach(NO_WINDOW, long.as_ptr()), UnknownName);
}

#[test]
fn a_hidden_window_is_paused_until_detached() {
    let class = wide("STATIC".as_ref());
    // SAFETY: the system `STATIC` class needs no registration; the other arguments are null.
    let window = unsafe {
        CreateWindowExW(
            0x80,
            class.as_ptr(),
            null(),
            0x8000_0000,
            0,
            0,
            64,
            64,
            null_mut(),
            null_mut(),
            null_mut(),
            null_mut(),
        )
    };
    assert!(!window.is_null());
    let engine = Engine::start();
    for preset in [null(), c"frosted".as_ptr()] {
        assert_eq!(engine.attach(window, preset), Good);
        engine.wait_for(window, VitrumWindowStatus::Paused);
    }
    // SAFETY: the engine is live.
    unsafe {
        assert_eq!(vitrum_set_cursor(engine.0, window, 1.0, 1.0), Good);
        assert_eq!(vitrum_detach(engine.0, window), Good);
    }
    engine.wait_for(window, VitrumWindowStatus::NotAttached);
    drop(engine);
    // SAFETY: made above on this thread.
    assert_ne!(unsafe { DestroyWindow(window) }, 0);
}

#[test]
fn an_engine_can_be_freed_on_another_thread() {
    fn shareable<T: Send + Sync>() {}
    shareable::<VitrumEngine>();
    let engines: Vec<usize> = (0..4)
        .map(|_| {
            let engine = Engine::start();
            let raw = engine.0 as usize;
            std::mem::forget(engine);
            raw
        })
        .collect();
    std::thread::spawn(move || {
        for raw in engines {
            drop(Engine(raw as *mut VitrumEngine));
        }
    })
    .join()
    .unwrap();
}

/// Cargo puts the DLL beside the test, or in the library's own folder next to the test's.
fn built_dll() -> std::path::PathBuf {
    let test = std::env::current_exe().unwrap();
    let beside = test.with_file_name("vitrum_capi.dll");
    if beside.exists() {
        return beside;
    }
    let units = test.ancestors().nth(3).unwrap();
    std::fs::read_dir(units)
        .unwrap()
        .map(|unit| unit.unwrap().path().join("out").join("vitrum_capi.dll"))
        .filter(|dll| dll.exists())
        .max_by_key(|dll| dll.metadata().unwrap().modified().unwrap())
        .expect("no vitrum_capi.dll was built")
}

#[test]
fn the_dll_exports_every_function_by_its_c_name() {
    let dll = built_dll();
    let path = wide(dll.as_os_str());
    // SAFETY: `path` ends in 0.
    let module = unsafe { LoadLibraryW(path.as_ptr()) };
    assert!(!module.is_null(), "cannot load {dll:?}");
    for name in [
        c"vitrum_abi_version",
        c"vitrum_engine_start",
        c"vitrum_engine_free",
        c"vitrum_attach",
        c"vitrum_detach",
        c"vitrum_set_cursor",
        c"vitrum_clear_cursor",
        c"vitrum_set_vibrancy",
        c"vitrum_window_status",
        c"vitrum_preset_count",
        c"vitrum_preset_name",
    ] {
        // SAFETY: `module` is loaded and `name` ends in 0.
        let address = unsafe { GetProcAddress(module, name.as_ptr()) };
        assert!(!address.is_null(), "{name:?} is not exported");
    }
}
