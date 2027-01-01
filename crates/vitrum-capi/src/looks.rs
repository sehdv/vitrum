//! Looks, shapes, lenses and per-window options.
//!
//! Every struct starts with `size`. Reading takes only the whole fields inside it and fills
//! the rest with defaults; writing stays inside the size the caller gives.

use std::ffi::{c_char, c_void};
use std::mem::{offset_of, size_of};
use std::ptr;

use vitrum::{
    CornerStyle, DropShadow, GlassOptions, GlassPattern, GlassShape, LensSpec, LookParams,
    MAX_LENSES, QualityTier, SurfaceRelief, ToneMode,
};

use crate::{VitrumEngine, VitrumResult, guard, preset_by_name, with_engine, with_window};

/// How the glass adapts to the backdrop, for [`VitrumLook::tone`].
#[repr(u32)]
#[derive(Debug, Clone, Copy)]
pub enum VitrumTone {
    Dark = 0,
    Light = 1,
    Auto = 2,
}

/// The relief pressed into the glass, for [`VitrumLook::pattern`].
#[repr(u32)]
#[derive(Debug, Clone, Copy)]
pub enum VitrumPattern {
    Smooth = 0,
    Fluted = 1,
    Reeded = 2,
    CrossReeded = 3,
    Prismatic = 4,
    Diamond = 5,
    Hammered = 6,
    Pebbled = 7,
    Seeded = 8,
    Rain = 9,
    Antique = 10,
}

/// The kind of a [`VitrumShape`].
#[repr(u32)]
#[derive(Debug, Clone, Copy)]
pub enum VitrumShapeKind {
    /// The whole window; `x`, `y`, `width` and `height` are ignored.
    FullWindow = 0,
    RoundedRect = 1,
    /// A pill; `corner_radius` and `squircle_power` are ignored.
    Capsule = 2,
}

/// The blur quality, for [`VitrumOptions::quality`].
#[repr(u32)]
#[derive(Debug, Clone, Copy)]
pub enum VitrumQuality {
    Performance = 0,
    Balanced = 1,
    Ultra = 2,
}

/// The optical values of the glass.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct VitrumLook {
    pub size: u32,
    pub frost: f32,
    pub tint: f32,
    pub refraction: f32,
    pub dispersion: f32,
    pub saturation: f32,
    pub rim_light: f32,
    pub grain: f32,
    /// Not 0: use `tint_color` instead of the tone's colour.
    pub has_tint_color: u32,
    pub tint_color: [f32; 3],
    /// A [`VitrumTone`].
    pub tone: u32,
    /// A [`VitrumPattern`].
    pub pattern: u32,
    pub pattern_scale: f32,
    pub pattern_depth: f32,
    pub pattern_angle: f32,
}

/// Where the glass sits in its window.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct VitrumShape {
    pub size: u32,
    /// A [`VitrumShapeKind`].
    pub kind: u32,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub corner_radius: f32,
    /// 0 for circular corners, else the squircle exponent.
    pub squircle_power: f32,
}

/// A floating lens.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct VitrumLens {
    pub size: u32,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub corner_radius: f32,
    pub opacity: f32,
    pub refraction_boost: f32,
    pub rim_boost: f32,
    pub tint_rgba: [f32; 4],
}

/// Everything about one window's glass.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct VitrumOptions {
    pub size: u32,
    pub cursor_sheen: f32,
    /// Null for the default look.
    pub look: *const VitrumLook,
    /// Null for the default shape.
    pub shape: *const VitrumShape,
    pub shadow_opacity: f32,
    pub shadow_blur: f32,
    pub shadow_offset_y: f32,
    /// A [`VitrumQuality`].
    pub quality: u32,
}

impl From<LookParams> for VitrumLook {
    fn from(look: LookParams) -> Self {
        Self {
            size: size_of::<Self>() as u32,
            frost: look.frost,
            tint: look.tint,
            refraction: look.refraction,
            dispersion: look.dispersion,
            saturation: look.saturation,
            rim_light: look.rim_light,
            grain: look.grain,
            has_tint_color: u32::from(look.tint_color.is_some()),
            tint_color: look.tint_color.unwrap_or_default(),
            tone: match look.tone {
                ToneMode::Dark => VitrumTone::Dark,
                ToneMode::Light => VitrumTone::Light,
                ToneMode::Auto => VitrumTone::Auto,
            } as u32,
            pattern: look.surface.pattern.id(),
            pattern_scale: look.surface.scale_px,
            pattern_depth: look.surface.depth,
            pattern_angle: look.surface.angle_deg,
        }
    }
}

fn default_shape() -> VitrumShape {
    // The values of `GlassShape::default()`; a test holds the two together.
    VitrumShape {
        size: size_of::<VitrumShape>() as u32,
        kind: VitrumShapeKind::FullWindow as u32,
        x: 0.0,
        y: 0.0,
        width: 0.0,
        height: 0.0,
        corner_radius: 12.0,
        squircle_power: 4.5,
    }
}

fn default_lens() -> VitrumLens {
    let lens = LensSpec::capsule(0.0, 0.0, 1.0, 1.0);
    VitrumLens {
        size: size_of::<VitrumLens>() as u32,
        x: lens.x,
        y: lens.y,
        width: lens.width,
        height: lens.height,
        corner_radius: lens.corner_radius,
        opacity: lens.opacity,
        refraction_boost: lens.refraction_boost,
        rim_boost: lens.rim_boost,
        tint_rgba: lens.tint_rgba,
    }
}

fn default_options() -> VitrumOptions {
    let options = GlassOptions::default();
    VitrumOptions {
        size: size_of::<VitrumOptions>() as u32,
        cursor_sheen: options.cursor_sheen,
        look: ptr::null(),
        shape: ptr::null(),
        shadow_opacity: options.shadow.opacity,
        shadow_blur: options.shadow.blur_px,
        shadow_offset_y: options.shadow.offset_y_px,
        quality: VitrumQuality::Balanced as u32,
    }
}

/// Copies the whole fields inside the caller's `size` over `value`.
///
/// # Safety
/// `T` is one of the structs above (`size` first, no padding, any bytes valid), `pointers`
/// holds the offsets of its pointer fields, every other field is made of 4-byte values, and
/// `from` is null or valid for reading the number of bytes its `size` says.
pub(crate) unsafe fn read_sized<T>(
    from: *const T,
    mut value: T,
    pointers: &[usize],
) -> Result<T, VitrumResult> {
    if from.is_null() {
        return Err(VitrumResult::Null);
    }
    // SAFETY: not null, and every struct starts with its size.
    let size = unsafe { from.cast::<u32>().read_unaligned() } as usize;
    if !(4..=size_of::<T>()).contains(&size) {
        return Err(VitrumResult::BadSize);
    }
    let mut whole = size & !3;
    for &start in pointers {
        if (start + 1..start + size_of::<usize>()).contains(&whole) {
            whole = start;
        }
    }
    // SAFETY: `whole` is at most `size` and at most the size of `T`; bytes need no alignment.
    unsafe {
        ptr::copy_nonoverlapping(from.cast::<u8>(), (&raw mut value).cast::<u8>(), whole);
    }
    Ok(value)
}

/// Writes the first `size` bytes of `value` to `out`, with the size field saying how many.
///
/// # Safety
/// `T` is one of the structs above, and `out` is null or valid for writing `size` bytes, or
/// the whole of `T` if that is less.
pub(crate) unsafe fn write_sized<T>(out: *mut T, mut value: T, size: u32) -> VitrumResult {
    if out.is_null() {
        return VitrumResult::Null;
    }
    if size < 4 {
        return VitrumResult::BadSize;
    }
    let length = (size as usize).min(size_of::<T>());
    // SAFETY: every struct starts with its `u32` size and has no padding; `out` takes
    // `length` bytes, which need no alignment.
    unsafe {
        (&raw mut value).cast::<u32>().write(length as u32);
        ptr::copy_nonoverlapping((&raw const value).cast::<u8>(), out.cast::<u8>(), length);
    }
    VitrumResult::Ok
}

/// The look behind `look`.
///
/// # Safety
/// `look` is null or valid for reading the number of bytes its `size` says.
pub unsafe fn read_look(look: *const VitrumLook) -> Result<LookParams, VitrumResult> {
    // SAFETY: passed on from the caller.
    let c = unsafe { read_sized(look, LookParams::default().into(), &[])? };
    let tone = [ToneMode::Dark, ToneMode::Light, ToneMode::Auto];
    let (Some(&tone), Some(&pattern)) = (
        tone.get(c.tone as usize),
        GlassPattern::ALL.get(c.pattern as usize),
    ) else {
        return Err(VitrumResult::BadValue);
    };
    Ok(LookParams {
        frost: c.frost,
        tint: c.tint,
        refraction: c.refraction,
        dispersion: c.dispersion,
        saturation: c.saturation,
        rim_light: c.rim_light,
        grain: c.grain,
        tint_color: (c.has_tint_color != 0).then_some(c.tint_color),
        tone,
        surface: SurfaceRelief::new(pattern, c.pattern_scale, c.pattern_depth, c.pattern_angle),
    })
}

/// The shape behind `shape`.
///
/// # Safety
/// `shape` is null or valid for reading the number of bytes its `size` says.
pub unsafe fn read_shape(shape: *const VitrumShape) -> Result<GlassShape, VitrumResult> {
    // SAFETY: passed on from the caller.
    let c = unsafe { read_sized(shape, default_shape(), &[])? };
    let corner_style = if c.squircle_power == 0.0 {
        CornerStyle::Circular
    } else {
        CornerStyle::Squircle(c.squircle_power)
    };
    let (x, y, width, height, corner_radius_px) = (c.x, c.y, c.width, c.height, c.corner_radius);
    match c.kind {
        0 => Ok(GlassShape::FullWindow {
            corner_radius_px,
            corner_style,
        }),
        1 => Ok(GlassShape::RoundedRect {
            x,
            y,
            width,
            height,
            corner_radius_px,
            corner_style,
        }),
        2 => Ok(GlassShape::Capsule {
            x,
            y,
            width,
            height,
        }),
        _ => Err(VitrumResult::BadValue),
    }
}

/// The lens behind `lens`.
///
/// # Safety
/// `lens` is null or valid for reading the number of bytes its `size` says.
pub unsafe fn read_lens(lens: *const VitrumLens) -> Result<LensSpec, VitrumResult> {
    // SAFETY: passed on from the caller.
    let c = unsafe { read_sized(lens, default_lens(), &[])? };
    Ok(LensSpec {
        x: c.x,
        y: c.y,
        width: c.width,
        height: c.height,
        corner_radius: c.corner_radius,
        opacity: c.opacity,
        refraction_boost: c.refraction_boost,
        rim_boost: c.rim_boost,
        tint_rgba: c.tint_rgba,
    })
}

/// The options behind `options`, with its look and shape.
///
/// # Safety
/// `options` is null or valid for reading the number of bytes its `size` says, and so are
/// its `look` and `shape`.
pub unsafe fn read_options(options: *const VitrumOptions) -> Result<GlassOptions, VitrumResult> {
    let pointers = [
        offset_of!(VitrumOptions, look),
        offset_of!(VitrumOptions, shape),
    ];
    // SAFETY: passed on from the caller.
    let c = unsafe { read_sized(options, default_options(), &pointers)? };
    let quality = [
        QualityTier::Performance,
        QualityTier::Balanced,
        QualityTier::Ultra,
    ];
    let Some(&quality) = quality.get(c.quality as usize) else {
        return Err(VitrumResult::BadValue);
    };
    let mut read = GlassOptions {
        shadow: DropShadow {
            opacity: c.shadow_opacity,
            blur_px: c.shadow_blur,
            offset_y_px: c.shadow_offset_y,
        },
        cursor_sheen: c.cursor_sheen,
        quality,
        ..GlassOptions::default()
    };
    if !c.look.is_null() {
        // SAFETY: not null, so the caller made it readable.
        read.look = unsafe { read_look(c.look)? };
    }
    if !c.shape.is_null() {
        // SAFETY: not null, so the caller made it readable.
        read.shape = unsafe { read_shape(c.shape)? };
    }
    Ok(read)
}

/// Writes the default look.
///
/// # Safety
/// `out` is null or valid for writing `size` bytes (or one `VitrumLook`, if that is less).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vitrum_look_init(out: *mut VitrumLook, size: u32) -> VitrumResult {
    // SAFETY: passed on from the caller.
    guard(|| unsafe { write_sized(out, LookParams::default().into(), size) })
}

/// Writes the look of the preset called `name` (any case).
///
/// # Safety
/// `name` is null or text ending in 0; `out` is null or valid for writing `size` bytes (or
/// one `VitrumLook`, if that is less).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vitrum_look_preset(
    name: *const c_char,
    out: *mut VitrumLook,
    size: u32,
) -> VitrumResult {
    guard(|| {
        // SAFETY: passed on from the caller.
        let preset = unsafe { preset_by_name(name) };
        match preset {
            // SAFETY: passed on from the caller.
            Ok(p) => unsafe { write_sized(out, LookParams::from_preset(p).into(), size) },
            Err(error) => error,
        }
    })
}

/// Writes the default shape: the whole window.
///
/// # Safety
/// `out` is null or valid for writing `size` bytes (or one `VitrumShape`, if that is less).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vitrum_shape_init(out: *mut VitrumShape, size: u32) -> VitrumResult {
    // SAFETY: passed on from the caller.
    guard(|| unsafe { write_sized(out, default_shape(), size) })
}

/// Writes a clear lens of one pixel; set its place and size.
///
/// # Safety
/// `out` is null or valid for writing `size` bytes (or one `VitrumLens`, if that is less).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vitrum_lens_init(out: *mut VitrumLens, size: u32) -> VitrumResult {
    // SAFETY: passed on from the caller.
    guard(|| unsafe { write_sized(out, default_lens(), size) })
}

/// Writes the default options, with a null look and shape.
///
/// # Safety
/// `out` is null or valid for writing `size` bytes (or one `VitrumOptions`, if that is less).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vitrum_options_init(out: *mut VitrumOptions, size: u32) -> VitrumResult {
    // SAFETY: passed on from the caller.
    guard(|| unsafe { write_sized(out, default_options(), size) })
}

/// Changes the look of all windows, smoothly if `animate` is not 0.
///
/// # Safety
/// `engine` is null or a live engine; `look` is null or valid for reading the number of
/// bytes its `size` says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vitrum_set_look(
    engine: *mut VitrumEngine,
    look: *const VitrumLook,
    animate: u32,
) -> VitrumResult {
    // SAFETY: the pointers are as the caller promises.
    unsafe {
        with_engine(engine, |e| match read_look(look) {
            Ok(look) => {
                if animate == 0 {
                    e.set_look(look);
                } else {
                    e.transition_look(look);
                }
                VitrumResult::Ok
            }
            Err(error) => error,
        })
    }
}

/// Attaches glass to a window with its own look, shape and shadow.
///
/// # Safety
/// `engine` is null or a live engine; `options` is null or valid for reading the
/// number of bytes its `size` says, and so are its `look` and `shape`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vitrum_attach_with(
    engine: *mut VitrumEngine,
    hwnd: *mut c_void,
    options: *const VitrumOptions,
) -> VitrumResult {
    // SAFETY: the pointers are as the caller promises.
    unsafe {
        with_window(engine, hwnd, |e, hwnd| match read_options(options) {
            Ok(options) => {
                e.attach(hwnd, options);
                VitrumResult::Ok
            }
            Err(error) => error,
        })
    }
}

/// Changes all options of an attached window.
///
/// # Safety
/// `engine` is null or a live engine; `options` is null or valid for reading the
/// number of bytes its `size` says, and so are its `look` and `shape`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vitrum_set_window_options(
    engine: *mut VitrumEngine,
    hwnd: *mut c_void,
    options: *const VitrumOptions,
) -> VitrumResult {
    // SAFETY: the pointers are as the caller promises.
    unsafe {
        with_window(engine, hwnd, |e, hwnd| match read_options(options) {
            Ok(options) => {
                e.set_window_options(hwnd, options);
                VitrumResult::Ok
            }
            Err(error) => error,
        })
    }
}

/// Puts a lens in `slot` (below 16) of a window, or removes it if `lens` is null. It moves
/// smoothly if `animate` is not 0, else at once.
///
/// # Safety
/// `engine` is null or a live engine; `lens` is null or valid for reading the number of
/// bytes its `size` says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vitrum_set_lens(
    engine: *mut VitrumEngine,
    hwnd: *mut c_void,
    slot: u32,
    lens: *const VitrumLens,
    animate: u32,
) -> VitrumResult {
    // SAFETY: the pointers are as the caller promises.
    unsafe {
        with_window(engine, hwnd, |e, hwnd| {
            let slot = slot as usize;
            if slot >= MAX_LENSES {
                return VitrumResult::BadValue;
            }
            let spec = match (!lens.is_null()).then(|| read_lens(lens)).transpose() {
                Ok(spec) => spec,
                Err(error) => return error,
            };
            if animate == 0 {
                e.set_lens_snapped(hwnd, slot, spec);
            } else {
                e.set_lens(hwnd, slot, spec);
            }
            VitrumResult::Ok
        })
    }
}
