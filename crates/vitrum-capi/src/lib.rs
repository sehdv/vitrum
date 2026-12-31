//! C interface of `vitrum`.
//!
//! Every function may be called from any thread. Functions that return a [`VitrumResult`]
//! never let a Rust panic cross into C: it becomes [`VitrumResult::Panic`].

use std::ffi::{CStr, c_char, c_void};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::ptr;

use vitrum::{GlassEngine, GlassOptions, GlassPreset, Hwnd, LookParams, WindowStatus};

mod extras;
mod looks;
pub use extras::*;
pub use looks::*;

/// The result of a call. Anything but `Ok` means the call did nothing.
#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VitrumResult {
    /// Done.
    Ok = 0,
    /// A required pointer was null.
    Null = 1,
    /// The window handle was null.
    BadWindow = 2,
    /// The name is unknown or not UTF-8.
    UnknownName = 3,
    /// A struct has a size this version does not know.
    BadSize = 4,
    /// A value is out of range.
    BadValue = 5,
    /// The library failed internally.
    Panic = 6,
}

/// What the engine does with a window.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VitrumWindowStatus {
    /// Not attached, or the engine has not taken the attach yet.
    NotAttached = 0,
    /// Drawing glass.
    Running = 1,
    /// Paused while the window cannot be seen.
    Paused = 2,
    /// Recovering after a lost device or a monitor change.
    Recovering = 3,
    /// Failed and detached.
    Fallback = 4,
}

/// A running engine. C only holds pointers to it.
pub struct VitrumEngine {
    pub(crate) engine: GlassEngine,
}

/// The preset names, in the order of [`GlassPreset::ALL`]; the length is checked at compile time.
const PRESET_NAMES: [&CStr; GlassPreset::ALL.len()] = [
    c"liquid",
    c"frosted",
    c"crystal",
    c"obsidian",
    c"acrylic",
    c"light_frost",
    c"vision_glass",
    c"midnight_smoke",
    c"aurora",
    c"warm_amber",
    c"fluted",
    c"reeded",
    c"cross_reeded",
    c"prismatic",
    c"diamond",
    c"hammered",
    c"pebbled",
    c"seeded",
    c"rain",
    c"antique",
    c"opal",
    c"sea_glass",
    c"cobalt",
];

fn status_code(status: Option<WindowStatus>) -> VitrumWindowStatus {
    match status {
        None => VitrumWindowStatus::NotAttached,
        Some(WindowStatus::Running) => VitrumWindowStatus::Running,
        Some(WindowStatus::Paused(_)) => VitrumWindowStatus::Paused,
        Some(WindowStatus::Recovering) => VitrumWindowStatus::Recovering,
        Some(WindowStatus::Fallback) => VitrumWindowStatus::Fallback,
    }
}

/// Runs `body` and keeps a panic from crossing into C.
pub(crate) fn guard(body: impl FnOnce() -> VitrumResult) -> VitrumResult {
    catch_unwind(AssertUnwindSafe(body)).unwrap_or(VitrumResult::Panic)
}

/// Runs `body` with the engine behind `engine`, guarded.
///
/// # Safety
/// `engine` is null or a live pointer from [`vitrum_engine_start`].
pub(crate) unsafe fn with_engine(
    engine: *mut VitrumEngine,
    body: impl FnOnce(&GlassEngine) -> VitrumResult,
) -> VitrumResult {
    // SAFETY: the caller passes null or a live engine; only shared access is taken.
    let engine = unsafe { engine.as_ref() };
    guard(|| engine.map_or(VitrumResult::Null, |e| body(&e.engine)))
}

/// Like [`with_engine`], for calls on one window.
///
/// # Safety
/// `engine` is null or a live pointer from [`vitrum_engine_start`].
pub(crate) unsafe fn with_window(
    engine: *mut VitrumEngine,
    hwnd: *mut c_void,
    body: impl FnOnce(&GlassEngine, Hwnd) -> VitrumResult,
) -> VitrumResult {
    // SAFETY: passed on from the caller.
    unsafe {
        with_engine(engine, |e| {
            Hwnd::new(hwnd as isize).map_or(VitrumResult::BadWindow, |h| body(e, h))
        })
    }
}

/// The preset called `name`, ignoring case and spaces around it.
///
/// # Safety
/// `name` is null or text ending in 0.
pub(crate) unsafe fn preset_by_name(name: *const c_char) -> Result<GlassPreset, VitrumResult> {
    if name.is_null() {
        return Err(VitrumResult::Null);
    }
    // SAFETY: not null, so the caller passed text ending in 0.
    let name = unsafe { CStr::from_ptr(name) };
    let name = name.to_str().map_err(|_| VitrumResult::UnknownName)?;
    PRESET_NAMES
        .iter()
        .zip(GlassPreset::ALL)
        .find(|(n, _)| n.to_bytes().eq_ignore_ascii_case(name.trim().as_bytes()))
        .map(|(_, preset)| preset)
        .ok_or(VitrumResult::UnknownName)
}

/// The version of this interface.
///
/// # Safety
/// Always safe to call.
#[unsafe(no_mangle)]
pub extern "C" fn vitrum_abi_version() -> u32 {
    1
}

/// Starts an engine and writes it to `out`. Free it with [`vitrum_engine_free`].
///
/// # Safety
/// `out` is null or valid for writing one pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vitrum_engine_start(out: *mut *mut VitrumEngine) -> VitrumResult {
    guard(|| {
        if out.is_null() {
            return VitrumResult::Null;
        }
        let engine = Box::new(VitrumEngine {
            engine: GlassEngine::default(),
        });
        // SAFETY: `out` is not null, so the caller made it valid for one write.
        unsafe { out.write(Box::into_raw(engine)) };
        VitrumResult::Ok
    })
}

/// Stops the engine and frees it. Null is ignored.
///
/// # Safety
/// `engine` is null or from [`vitrum_engine_start`], not freed before, and not used by any
/// call during or after this one.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vitrum_engine_free(engine: *mut VitrumEngine) {
    guard(|| {
        if !engine.is_null() {
            // SAFETY: from `Box::into_raw`, and the caller frees it only once.
            drop(unsafe { Box::from_raw(engine) });
        }
        VitrumResult::Ok
    });
}

/// Attaches glass to a window. `preset` is a name from [`vitrum_preset_name`] (any case), or
/// null for the default look.
///
/// # Safety
/// `engine` is null or a live engine; `preset` is null or text ending in 0.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vitrum_attach(
    engine: *mut VitrumEngine,
    hwnd: *mut c_void,
    preset: *const c_char,
) -> VitrumResult {
    // SAFETY: `engine` is null or live, as the caller promises.
    unsafe {
        with_window(engine, hwnd, |e, hwnd| {
            let mut options = GlassOptions::default();
            if !preset.is_null() {
                // SAFETY: not null, so the caller passed text ending in 0.
                match preset_by_name(preset) {
                    Ok(preset) => options.look = LookParams::from_preset(preset),
                    Err(result) => return result,
                }
            }
            e.attach(hwnd, options);
            VitrumResult::Ok
        })
    }
}

/// Removes the glass from a window.
///
/// # Safety
/// `engine` is null or a live engine.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vitrum_detach(
    engine: *mut VitrumEngine,
    hwnd: *mut c_void,
) -> VitrumResult {
    // SAFETY: `engine` is null or live, as the caller promises.
    unsafe {
        with_window(engine, hwnd, |e, hwnd| {
            e.detach(hwnd);
            VitrumResult::Ok
        })
    }
}

/// Tells the engine where the cursor is, in physical pixels from the window's corner.
///
/// # Safety
/// `engine` is null or a live engine.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vitrum_set_cursor(
    engine: *mut VitrumEngine,
    hwnd: *mut c_void,
    x: f32,
    y: f32,
) -> VitrumResult {
    // SAFETY: `engine` is null or live, as the caller promises.
    unsafe {
        with_window(engine, hwnd, |e, hwnd| {
            e.set_cursor(hwnd, Some([x, y]));
            VitrumResult::Ok
        })
    }
}

/// Tells the engine the cursor has left the window.
///
/// # Safety
/// `engine` is null or a live engine.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vitrum_clear_cursor(
    engine: *mut VitrumEngine,
    hwnd: *mut c_void,
) -> VitrumResult {
    // SAFETY: `engine` is null or live, as the caller promises.
    unsafe {
        with_window(engine, hwnd, |e, hwnd| {
            e.set_cursor(hwnd, None);
            VitrumResult::Ok
        })
    }
}

/// Sets how strongly the tint follows the backdrop, from 0 (off) to 1, for all windows.
///
/// # Safety
/// `engine` is null or a live engine.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vitrum_set_vibrancy(
    engine: *mut VitrumEngine,
    strength: f32,
) -> VitrumResult {
    // SAFETY: `engine` is null or live, as the caller promises.
    unsafe {
        with_engine(engine, |e| {
            e.set_vibrancy(strength);
            VitrumResult::Ok
        })
    }
}

/// Writes the state of a window to `out`. The engine works in the background, so a window
/// can still be `NotAttached` right after [`vitrum_attach`].
///
/// # Safety
/// `engine` is null or a live engine; `out` is null or valid for writing one status.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vitrum_window_status(
    engine: *mut VitrumEngine,
    hwnd: *mut c_void,
    out: *mut VitrumWindowStatus,
) -> VitrumResult {
    // SAFETY: `engine` is null or live, as the caller promises.
    unsafe {
        with_window(engine, hwnd, |e, hwnd| {
            if out.is_null() {
                return VitrumResult::Null;
            }
            // SAFETY: `out` is not null, so the caller made it valid for one write.
            out.write(status_code(e.status(hwnd)));
            VitrumResult::Ok
        })
    }
}

/// How many presets there are.
///
/// # Safety
/// Always safe to call.
#[unsafe(no_mangle)]
pub extern "C" fn vitrum_preset_count() -> u32 {
    PRESET_NAMES.len() as u32
}

/// The name of preset `index`, or null when out of range. The text is static: do not free it.
///
/// # Safety
/// Always safe to call.
#[unsafe(no_mangle)]
pub extern "C" fn vitrum_preset_name(index: u32) -> *const c_char {
    PRESET_NAMES
        .get(index as usize)
        .map_or(ptr::null(), |name| name.as_ptr())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_window_status_has_its_own_code() {
        use VitrumWindowStatus::{Fallback, NotAttached, Paused, Recovering, Running};
        use vitrum::WindowVisibility::{Destroyed, Hidden};
        let cases = [
            (None, NotAttached),
            (Some(WindowStatus::Running), Running),
            (Some(WindowStatus::Paused(Hidden)), Paused),
            (Some(WindowStatus::Paused(Destroyed)), Paused),
            (Some(WindowStatus::Recovering), Recovering),
            (Some(WindowStatus::Fallback), Fallback),
        ];
        for (status, wanted) in cases {
            assert_eq!(status_code(status), wanted, "{status:?}");
        }
    }

    #[test]
    fn preset_by_name_reads_c_text() {
        let cases = [
            (c"liquid", Ok(GlassPreset::Liquid)),
            (c" COBALT\n", Ok(GlassPreset::Cobalt)),
            (c"Sea_Glass", Ok(GlassPreset::SeaGlass)),
            (c"seaglass", Err(VitrumResult::UnknownName)),
            (c"", Err(VitrumResult::UnknownName)),
            (c"\xff", Err(VitrumResult::UnknownName)),
        ];
        for (name, wanted) in cases {
            // SAFETY: static text ending in 0.
            assert_eq!(unsafe { preset_by_name(name.as_ptr()) }, wanted, "{name:?}");
        }
        // SAFETY: null is allowed.
        let none = unsafe { preset_by_name(ptr::null()) };
        assert_eq!(none, Err(VitrumResult::Null));
    }

    #[test]
    fn a_panic_becomes_a_result_and_the_next_call_works() {
        let number = 7;
        let cases: [fn() -> VitrumResult; 3] = [
            || panic!("text"),
            || std::panic::panic_any(String::from("owned")),
            || std::panic::panic_any(7_u8),
        ];
        for case in cases {
            assert_eq!(guard(case), VitrumResult::Panic);
            assert_eq!(guard(|| VitrumResult::Ok), VitrumResult::Ok);
        }
        assert_eq!(guard(|| panic!("formatted {number}")), VitrumResult::Panic);
    }
}
