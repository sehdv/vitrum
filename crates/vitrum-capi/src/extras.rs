//! Liquid shapes and effects, one value per window.
//!
//! Sizes work as for the looks: reading takes only the whole fields inside `size` and fills
//! the rest with defaults.

use std::ffi::c_void;
use std::mem::size_of;

use vitrum::{FrostFade, GlassEffects, LiquidParams};

use crate::looks::{read_sized, write_sized};
use crate::{VitrumEngine, VitrumResult, guard, with_window};

/// The liquid glass of one window.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct VitrumLiquid {
    pub size: u32,
    /// Distance in px below which lenses join, up to 64; 0 is off.
    pub merge_px: f32,
    /// Lens slots that may join: bit `n` is slot `n`. 0xFFFF is all slots; a larger value
    /// is out of range.
    pub merge_slots: u32,
    /// Lens corner power, 2 to 8; 2 is circular.
    pub lens_corner_power: f32,
    /// Not 0: use `corner_radii` instead of the shape's own radius.
    pub has_corner_radii: u32,
    /// Pane radii in px: top left, top right, bottom right, bottom left.
    pub corner_radii: [f32; 4],
    /// Not 0: fade the frost from `frost_start` to `frost_end`; 0 frosts the whole pane.
    pub has_frost_fade: u32,
    /// The point without frost, in window fractions (0 to 1).
    pub frost_start: [f32; 2],
    /// The point with the look's full frost, in window fractions.
    pub frost_end: [f32; 2],
    /// Strength of the whole effect, 0 to 1.
    pub presence: f32,
}

/// The effects of one window that change by themselves: thin film, water light, grain.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct VitrumEffects {
    pub size: u32,
    /// Thin film strength, 0 to 1.
    pub film: f32,
    /// Mean film thickness, 80 to 1200 nm.
    pub film_nm: f32,
    /// How much the thickness varies over the pane, 0 to 1.
    pub film_variation: f32,
    /// Water light strength, 0 to 1.
    pub caustics: f32,
    /// Size of the water light pattern, 24 to 800 px.
    pub caustic_scale_px: f32,
    /// Not 0: the grain changes over time.
    pub grain_motion: u32,
    /// Speed of film and water light, 0 to 4; 0 is still.
    pub speed: f32,
}

fn default_liquid() -> VitrumLiquid {
    let liquid = LiquidParams::default();
    let fade = liquid.frost_fade.unwrap_or(FrostFade {
        start: [0.0; 2],
        end: [0.0; 2],
    });
    VitrumLiquid {
        size: size_of::<VitrumLiquid>() as u32,
        merge_px: liquid.merge_px,
        merge_slots: liquid.merge_slots.into(),
        lens_corner_power: liquid.lens_corner_power,
        has_corner_radii: liquid.corner_radii.is_some().into(),
        corner_radii: liquid.corner_radii.unwrap_or_default(),
        has_frost_fade: liquid.frost_fade.is_some().into(),
        frost_start: fade.start,
        frost_end: fade.end,
        presence: liquid.presence,
    }
}

fn default_effects() -> VitrumEffects {
    let effects = GlassEffects::default();
    VitrumEffects {
        size: size_of::<VitrumEffects>() as u32,
        film: effects.film,
        film_nm: effects.film_nm,
        film_variation: effects.film_variation,
        caustics: effects.caustics,
        caustic_scale_px: effects.caustic_scale_px,
        grain_motion: effects.grain_motion.into(),
        speed: effects.speed,
    }
}

/// The liquid glass behind `liquid`.
///
/// # Safety
/// `liquid` is null or valid for reading the number of bytes its `size` says.
pub unsafe fn read_liquid(liquid: *const VitrumLiquid) -> Result<LiquidParams, VitrumResult> {
    // SAFETY: passed on from the caller.
    let c = unsafe { read_sized(liquid, default_liquid(), &[])? };
    Ok(LiquidParams {
        merge_px: c.merge_px,
        merge_slots: u16::try_from(c.merge_slots).map_err(|_| VitrumResult::BadValue)?,
        lens_corner_power: c.lens_corner_power,
        corner_radii: (c.has_corner_radii != 0).then_some(c.corner_radii),
        frost_fade: (c.has_frost_fade != 0).then_some(FrostFade {
            start: c.frost_start,
            end: c.frost_end,
        }),
        presence: c.presence,
    })
}

/// The effects behind `effects`.
///
/// # Safety
/// `effects` is null or valid for reading the number of bytes its `size` says.
pub unsafe fn read_effects(effects: *const VitrumEffects) -> Result<GlassEffects, VitrumResult> {
    // SAFETY: passed on from the caller.
    let c = unsafe { read_sized(effects, default_effects(), &[])? };
    Ok(GlassEffects {
        film: c.film,
        film_nm: c.film_nm,
        film_variation: c.film_variation,
        caustics: c.caustics,
        caustic_scale_px: c.caustic_scale_px,
        grain_motion: c.grain_motion != 0,
        speed: c.speed,
    })
}

/// Writes the default liquid glass: nothing joins and the whole pane is frosted.
///
/// # Safety
/// `out` is null or valid for writing `size` bytes (or one `VitrumLiquid`, if that is less).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vitrum_liquid_init(out: *mut VitrumLiquid, size: u32) -> VitrumResult {
    // SAFETY: passed on from the caller.
    guard(|| unsafe { write_sized(out, default_liquid(), size) })
}

/// Writes the default effects: all off.
///
/// # Safety
/// `out` is null or valid for writing `size` bytes (or one `VitrumEffects`, if that is less).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vitrum_effects_init(out: *mut VitrumEffects, size: u32) -> VitrumResult {
    // SAFETY: passed on from the caller.
    guard(|| unsafe { write_sized(out, default_effects(), size) })
}

/// Sets the liquid glass of a window.
///
/// # Safety
/// `engine` is null or a live engine; `liquid` is null or valid for reading the number of
/// bytes its `size` says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vitrum_set_liquid(
    engine: *mut VitrumEngine,
    hwnd: *mut c_void,
    liquid: *const VitrumLiquid,
) -> VitrumResult {
    // SAFETY: the pointers are as the caller promises.
    unsafe {
        with_window(engine, hwnd, |e, hwnd| match read_liquid(liquid) {
            Ok(liquid) => {
                e.set_liquid(hwnd, liquid);
                VitrumResult::Ok
            }
            Err(error) => error,
        })
    }
}

/// Sets the effects of a window, kept until it is detached.
///
/// # Safety
/// `engine` is null or a live engine; `effects` is null or valid for reading the number of
/// bytes its `size` says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vitrum_set_effects(
    engine: *mut VitrumEngine,
    hwnd: *mut c_void,
    effects: *const VitrumEffects,
) -> VitrumResult {
    // SAFETY: the pointers are as the caller promises.
    unsafe {
        with_window(engine, hwnd, |e, hwnd| match read_effects(effects) {
            Ok(effects) => {
                e.set_effects(hwnd, effects);
                VitrumResult::Ok
            }
            Err(error) => error,
        })
    }
}
