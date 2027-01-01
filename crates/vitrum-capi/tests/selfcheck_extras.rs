//! Liquid shapes and effects, called as C would call them.

use std::ffi::c_void;
use std::fmt::Debug;
use std::mem::{MaybeUninit, offset_of, size_of};
use std::ptr::{null, null_mut};

use vitrum::{FrostFade, GlassEffects, LiquidParams};
use vitrum_capi::VitrumResult::{BadSize, BadValue, BadWindow, Null, Ok as Good};
use vitrum_capi::*;

/// No window has this handle.
const NO_WINDOW: *mut c_void = 0x7FFF_FFF0_usize as *mut c_void;
const JUNK: u8 = 0xAB;

type Init<T> = unsafe extern "C" fn(*mut T, u32) -> VitrumResult;
type Read<C, R> = unsafe fn(*const C) -> Result<R, VitrumResult>;
type Set<C> = unsafe extern "C" fn(*mut VitrumEngine, *mut c_void, *const C) -> VitrumResult;

fn init<T>(f: Init<T>) -> T {
    let mut out = MaybeUninit::<T>::zeroed();
    // SAFETY: `out` holds a whole `T`; zero is valid for these plain structs.
    unsafe {
        assert_eq!(f(out.as_mut_ptr(), size_of::<T>() as u32), Good);
        out.assume_init()
    }
}

fn liquid() -> VitrumLiquid {
    init(vitrum_liquid_init)
}
fn effects() -> VitrumEffects {
    init(vitrum_effects_init)
}
fn read_l(c: &VitrumLiquid) -> Result<LiquidParams, VitrumResult> {
    // SAFETY: a whole struct, and no test gives it a larger size than it has.
    unsafe { read_liquid(c) }
}
fn read_e(c: &VitrumEffects) -> Result<GlassEffects, VitrumResult> {
    // SAFETY: as above.
    unsafe { read_effects(c) }
}

#[test]
fn inits_are_the_rust_defaults() {
    let (l, e) = (liquid(), effects());
    assert_eq!(l.size as usize, size_of::<VitrumLiquid>());
    assert_eq!(e.size as usize, size_of::<VitrumEffects>());
    assert_eq!(read_l(&l), Ok(LiquidParams::default()));
    assert_eq!(read_e(&e), Ok(GlassEffects::default()));
    assert_eq!(l.merge_slots, 0xFFFF);
    assert_eq!(
        (l.has_corner_radii, l.has_frost_fade, e.grain_motion),
        (0, 0, 0)
    );
}

/// One change to the C struct, and the same change to the Rust value.
type Row<C, R> = (fn(&mut C), fn(&mut R));

fn arrives<C: Copy, R: PartialEq + Debug + Default>(
    base: C,
    read: fn(&C) -> Result<R, VitrumResult>,
    rows: &[Row<C, R>],
) {
    for (row, (change, wanted)) in rows.iter().enumerate() {
        let (mut c, mut r) = (base, R::default());
        change(&mut c);
        wanted(&mut r);
        assert_eq!(read(&c), Ok(r), "row {row}");
    }
}

const FADE: FrostFade = FrostFade {
    start: [0.0, 0.0],
    end: [0.0, 0.0],
};

#[test]
fn every_field_arrives() {
    let liquid_rows: &[Row<VitrumLiquid, LiquidParams>] = &[
        (|c| c.merge_px = 24.0, |r| r.merge_px = 24.0),
        (|c| c.merge_slots = 0, |r| r.merge_slots = 0),
        (|c| c.merge_slots = 0x8005, |r| r.merge_slots = 0x8005),
        (|c| c.lens_corner_power = 4.0, |r| r.lens_corner_power = 4.0),
        (|c| c.presence = 0.25, |r| r.presence = 0.25),
        (
            |c| c.has_corner_radii = 1,
            |r| r.corner_radii = Some([0.0; 4]),
        ),
        (
            |c| (c.has_corner_radii, c.corner_radii) = (u32::MAX, [1.0, 2.0, 3.0, 4.0]),
            |r| r.corner_radii = Some([1.0, 2.0, 3.0, 4.0]),
        ),
        (|c| c.corner_radii = [1.0; 4], |_| {}),
        (|c| c.has_frost_fade = 1, |r| r.frost_fade = Some(FADE)),
        (
            |c| (c.has_frost_fade, c.frost_start, c.frost_end) = (2, [0.1, 0.2], [0.3, 0.4]),
            |r| {
                r.frost_fade = Some(FrostFade {
                    start: [0.1, 0.2],
                    end: [0.3, 0.4],
                });
            },
        ),
        (
            |c| (c.frost_start, c.frost_end) = ([1.0; 2], [1.0; 2]),
            |_| {},
        ),
    ];
    arrives(liquid(), read_l, liquid_rows);
    let effect_rows: &[Row<VitrumEffects, GlassEffects>] = &[
        (|c| c.film = 0.5, |r| r.film = 0.5),
        (|c| c.film_nm = 900.0, |r| r.film_nm = 900.0),
        (|c| c.film_variation = 0.9, |r| r.film_variation = 0.9),
        (|c| c.caustics = 0.7, |r| r.caustics = 0.7),
        (|c| c.caustic_scale_px = 33.0, |r| r.caustic_scale_px = 33.0),
        (|c| c.grain_motion = 1, |r| r.grain_motion = true),
        (|c| c.grain_motion = 2, |r| r.grain_motion = true),
        (|c| c.grain_motion = u32::MAX, |r| r.grain_motion = true),
        (|c| c.speed = 2.0, |r| r.speed = 2.0),
    ];
    arrives(effects(), read_e, effect_rows);
}

#[test]
fn only_sixteen_merge_slots_exist() {
    for slots in [0x1_0000, 0x1_0001, 0x8000_0000, u32::MAX] {
        let mut c = liquid();
        c.merge_slots = slots;
        assert_eq!(read_l(&c), Err(BadValue), "{slots:#x}");
    }
}

#[test]
fn floats_pass_through_untouched() {
    for v in [
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
        -0.0,
        -1.0,
        f32::MAX,
    ] {
        let mut l = liquid();
        (l.merge_px, l.lens_corner_power, l.presence) = (v, v, v);
        (l.has_corner_radii, l.corner_radii) = (1, [v; 4]);
        (l.has_frost_fade, l.frost_start, l.frost_end) = (1, [v; 2], [v; 2]);
        let r = read_l(&l).unwrap();
        let fade = r.frost_fade.unwrap();
        let all = [r.merge_px, r.lens_corner_power, r.presence];
        for got in all
            .into_iter()
            .chain(r.corner_radii.unwrap())
            .chain(fade.start)
            .chain(fade.end)
        {
            assert_eq!(got.to_bits(), v.to_bits());
        }
        let mut e = effects();
        (e.film, e.film_nm, e.film_variation) = (v, v, v);
        (e.caustics, e.caustic_scale_px, e.speed) = (v, v, v);
        let r = read_e(&e).unwrap();
        for got in [
            r.film,
            r.film_nm,
            r.film_variation,
            r.caustics,
            r.caustic_scale_px,
            r.speed,
        ] {
            assert_eq!(got.to_bits(), v.to_bits());
        }
    }
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn VirtualAlloc(addr: *mut c_void, size: usize, kind: u32, protect: u32) -> *mut u8;
    fn VirtualProtect(addr: *mut c_void, size: usize, protect: u32, old: *mut u32) -> i32;
    fn VirtualFree(addr: *mut c_void, size: usize, kind: u32) -> i32;
}

const PAGE: usize = 4096;

/// A writable page with an unreadable page right after it.
struct Edge(*mut u8);

impl Edge {
    fn new() -> Self {
        // SAFETY: two fresh pages, the second one closed.
        unsafe {
            let base = VirtualAlloc(null_mut(), 2 * PAGE, 0x3000, 0x04);
            assert!(!base.is_null());
            let mut old = 0;
            assert_ne!(
                VirtualProtect(base.add(PAGE).cast(), PAGE, 0x01, &mut old),
                0
            );
            Self(base)
        }
    }

    /// The last `len` bytes before the closed page.
    fn at(&self, len: usize) -> *mut u8 {
        // SAFETY: `len` is at most one page.
        unsafe { self.0.add(PAGE - len) }
    }
}

impl Drop for Edge {
    fn drop(&mut self) {
        // SAFETY: from `VirtualAlloc`, freed once.
        unsafe { VirtualFree(self.0.cast(), 0, 0x8000) };
    }
}

/// Every size the caller may name, with no byte past it: whole fields arrive, the rest are
/// the defaults.
fn sizes<C: Copy, R: PartialEq + Debug>(full: C, default: C, read: Read<C, R>) {
    let edge = Edge::new();
    let all = size_of::<C>();
    for size in 0..=all + 8 {
        let len = size.clamp(4, all);
        let at = edge.at(len);
        // SAFETY: `len` bytes of `full` fit before the closed page.
        let got = unsafe {
            at.copy_from_nonoverlapping((&raw const full).cast(), len);
            at.cast::<u32>().write_unaligned(size as u32);
            read(at.cast())
        };
        if !(4..=all).contains(&size) {
            assert_eq!(got, Err(BadSize), "size {size}");
            continue;
        }
        let mut wanted = default;
        // SAFETY: whole fields of one struct over another; then both are whole.
        let wanted = unsafe {
            (&raw mut wanted)
                .cast::<u8>()
                .copy_from_nonoverlapping((&raw const full).cast(), size & !3);
            read(&wanted)
        };
        assert_eq!(got, wanted, "size {size}");
    }
}

#[test]
fn a_smaller_struct_gives_only_its_whole_fields() {
    let mut l = liquid();
    (l.merge_px, l.merge_slots, l.lens_corner_power, l.presence) = (9.0, 5, 3.0, 0.5);
    (l.has_corner_radii, l.corner_radii) = (1, [1.0, 2.0, 3.0, 4.0]);
    (l.has_frost_fade, l.frost_start, l.frost_end) = (1, [0.1, 0.2], [0.3, 0.4]);
    sizes(l, liquid(), read_liquid);
    let mut e = effects();
    (e.film, e.film_nm, e.film_variation, e.caustics) = (0.1, 100.0, 0.2, 0.3);
    (e.caustic_scale_px, e.grain_motion, e.speed) = (50.0, 1, 2.0);
    sizes(e, effects(), read_effects);
    assert_eq!(offset_of!(VitrumLiquid, size), 0);
    assert_eq!(offset_of!(VitrumEffects, size), 0);
}

fn writes<T>(f: Init<T>, wanted: T) {
    let edge = Edge::new();
    let all = size_of::<T>();
    // SAFETY: a null `out` is allowed.
    assert_eq!(unsafe { f(null_mut(), all as u32) }, Null);
    for size in 0..=all + 8 {
        let room = size.min(all);
        let at = edge.at(room);
        // SAFETY: `room` bytes are writable and the next one is not.
        let (result, got) = unsafe {
            at.write_bytes(JUNK, room);
            let result = f(at.cast(), size as u32);
            (result, std::slice::from_raw_parts(at, room).to_vec())
        };
        if size < 4 {
            assert_eq!(result, BadSize, "size {size}");
            assert!(got.iter().all(|&b| b == JUNK), "size {size}");
            continue;
        }
        assert_eq!(result, Good, "size {size}");
        assert_eq!(got[..4], (room as u32).to_le_bytes(), "size {size}");
        // SAFETY: `wanted` is a whole struct without padding.
        let wanted = unsafe { std::slice::from_raw_parts((&raw const wanted).cast::<u8>(), room) };
        assert_eq!(got[4..], wanted[4..], "size {size}");
    }
}

#[test]
fn writers_stay_inside_the_size_given() {
    writes(vitrum_liquid_init, liquid());
    writes(vitrum_effects_init, effects());
}

fn calls<C: Copy>(set: Set<C>, good: C, size: fn(&mut C) -> &mut u32) {
    let mut engine = null_mut();
    // SAFETY: `engine` is a live local pointer.
    assert_eq!(unsafe { vitrum_engine_start(&mut engine) }, Good);
    let call = |engine, hwnd, value: *const C| {
        // SAFETY: null or live pointers, and structs no larger than their size says.
        unsafe { set(engine, hwnd, value) }
    };
    let (mut small, mut large) = (good, good);
    *size(&mut small) = 3;
    *size(&mut large) += 4;
    assert_eq!(call(null_mut(), NO_WINDOW, &good), Null);
    assert_eq!(call(null_mut(), null_mut(), null()), Null);
    assert_eq!(call(engine, null_mut(), &good), BadWindow);
    assert_eq!(call(engine, null_mut(), null()), BadWindow);
    assert_eq!(call(engine, NO_WINDOW, null()), Null);
    assert_eq!(call(engine, NO_WINDOW, &small), BadSize);
    assert_eq!(call(engine, NO_WINDOW, &large), BadSize);
    assert_eq!(call(engine, NO_WINDOW, &good), Good);
    // SAFETY: from start, freed once.
    unsafe { vitrum_engine_free(engine) };
}

#[test]
fn engine_calls_check_their_input_as_set_look_does() {
    calls(vitrum_set_liquid, liquid(), |c| &mut c.size);
    calls(vitrum_set_effects, effects(), |c| &mut c.size);
    let mut bad = liquid();
    bad.merge_slots = u32::MAX;
    let mut engine = null_mut();
    // SAFETY: live local pointers; the engine is freed once.
    unsafe {
        assert_eq!(vitrum_engine_start(&mut engine), Good);
        assert_eq!(vitrum_set_liquid(engine, NO_WINDOW, &bad), BadValue);
        assert_eq!(vitrum_set_liquid(engine, NO_WINDOW, &liquid()), Good);
        vitrum_engine_free(engine);
    }
}

// The attack: the structs as the plain 32-bit words a C compiler lays out, in header order.

const F0: u32 = 0;
const F1: u32 = 1.0_f32.to_bits();
const F2: u32 = 2.0_f32.to_bits();
/// The Rust defaults as words.
const LIQUID_WORDS: [u32; 15] = [60, F0, 0xFFFF, F2, 0, F0, F0, F0, F0, 0, F0, F0, F0, F0, F1];
const EFFECT_WORDS: [u32; 8] = [
    32,
    F0,
    420.0_f32.to_bits(),
    0.35_f32.to_bits(),
    F0,
    140.0_f32.to_bits(),
    0,
    F0,
];

#[test]
fn inits_write_every_default_word() {
    assert_eq!(size_of::<VitrumLiquid>(), 4 * LIQUID_WORDS.len());
    assert_eq!(size_of::<VitrumEffects>(), 4 * EFFECT_WORDS.len());
    let (mut l, mut e) = ([0xABAB_ABAB_u32; 15], [0xABAB_ABAB_u32; 8]);
    // SAFETY: the arrays hold the whole structs.
    unsafe {
        assert_eq!(vitrum_liquid_init(l.as_mut_ptr().cast(), 60), Good);
        assert_eq!(vitrum_effects_init(e.as_mut_ptr().cast(), 32), Good);
    }
    assert_eq!(l, LIQUID_WORDS);
    assert_eq!(e, EFFECT_WORDS);
}

/// What a C caller's words mean, worked out from the header alone.
fn liquid_model(w: &[u32; 15]) -> Option<Vec<u32>> {
    if w[2] > 0xFFFF {
        return None;
    }
    let mut out = vec![w[1], w[2], w[3], w[14], u32::from(w[4] != 0)];
    if w[4] != 0 {
        out.extend(&w[5..9]);
    }
    out.push(u32::from(w[9] != 0));
    if w[9] != 0 {
        out.extend(&w[10..14]);
    }
    Some(out)
}

fn liquid_words(p: LiquidParams) -> Vec<u32> {
    let mut out = vec![
        p.merge_px.to_bits(),
        p.merge_slots.into(),
        p.lens_corner_power.to_bits(),
        p.presence.to_bits(),
        p.corner_radii.is_some().into(),
    ];
    out.extend(p.corner_radii.into_iter().flatten().map(f32::to_bits));
    out.push(p.frost_fade.is_some().into());
    if let Some(f) = p.frost_fade {
        out.extend(f.start.into_iter().chain(f.end).map(f32::to_bits));
    }
    out
}

fn effect_words(e: GlassEffects) -> [u32; 7] {
    [
        e.film.to_bits(),
        e.film_nm.to_bits(),
        e.film_variation.to_bits(),
        e.caustics.to_bits(),
        e.caustic_scale_px.to_bits(),
        e.grain_motion.into(),
        e.speed.to_bits(),
    ]
}

#[test]
fn random_words_at_every_size_and_alignment() {
    let mut seed = 0x9E37_79B9_7F4A_7C15_u64;
    let mut random = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    let edges = [0, 1, 2, 0xFFFF, 0x1_0000, F1, u32::MAX, f32::NAN.to_bits()];
    let mut word = move || match random() % 3 {
        0 => edges[(random() % 8) as usize],
        1 => (random() % 0x2_0000) as u32,
        _ => random() as u32,
    };
    let (mut cases, mut refused, mut read) = (0, 0, 0);
    for round in 0..20_000_u32 {
        let size = round % 70;
        let shift = (round / 70 % 4) as usize;
        let mut given = [0_u32; 15];
        given.fill_with(&mut word);
        given[0] = size;
        // The words a reader may use: whole ones inside `size`, else the default.
        let seen = |i: usize, default: u32| {
            if i > 0 && i < size as usize / 4 {
                given[i]
            } else {
                default
            }
        };
        let mut bytes = [0_u8; 64];
        for (to, from) in bytes[shift..].chunks_mut(4).zip(given) {
            to.copy_from_slice(&from.to_le_bytes());
        }
        let at = bytes[shift..].as_ptr();
        // SAFETY: 60 readable bytes, and a larger size is refused before any are read.
        let (l, e) = unsafe { (read_liquid(at.cast()), read_effects(at.cast())) };
        let l = l.map(liquid_words);
        if (4..=60).contains(&size) {
            let seen = std::array::from_fn(|i| seen(i, LIQUID_WORDS[i]));
            assert_eq!(l, liquid_model(&seen).ok_or(BadValue), "{size} {given:?}");
            refused += u32::from(l.is_err());
            read += u32::from(l.is_ok());
        } else {
            assert_eq!(l, Err(BadSize), "size {size}");
        }
        let e = e.map(effect_words);
        if (4..=32).contains(&size) {
            let mut wanted: [u32; 7] = std::array::from_fn(|i| seen(i + 1, EFFECT_WORDS[i + 1]));
            wanted[5] = u32::from(wanted[5] != 0);
            assert_eq!(e, Ok(wanted), "{size} {given:?}");
        } else {
            assert_eq!(e, Err(BadSize), "size {size}");
        }
        cases += 1;
    }
    assert_eq!(cases, 20_000);
    assert!(refused > 500 && read > 500, "{refused} {read}");
}

#[test]
fn inits_take_any_alignment() {
    for shift in 0..4 {
        let mut bytes = [JUNK; 68];
        // SAFETY: 64 bytes follow any shift below 4.
        let result = unsafe { vitrum_liquid_init(bytes[shift..].as_mut_ptr().cast(), 60) };
        assert_eq!(result, Good);
        let wanted: Vec<u8> = LIQUID_WORDS.iter().flat_map(|w| w.to_le_bytes()).collect();
        assert_eq!(bytes[shift..shift + 60], wanted[..], "shift {shift}");
        assert!(bytes[shift + 60..].iter().all(|&b| b == JUNK));
        assert!(bytes[..shift].iter().all(|&b| b == JUNK));
    }
}

type Resize = fn(u32) -> u32;

#[test]
fn every_wrong_call_gets_the_code_the_look_functions_give() {
    let mut live = null_mut();
    // SAFETY: `live` is a live local pointer.
    assert_eq!(unsafe { vitrum_engine_start(&mut live) }, Good);
    let mut cases = 0;
    for engine in [null_mut(), live] {
        for hwnd in [null_mut(), NO_WINDOW, usize::MAX as *mut c_void] {
            // `None` is a null struct; else the size, as a change to today's.
            let sizes: [Option<Resize>; 13] = [
                None,
                Some(|_| 0),
                Some(|_| 1),
                Some(|_| 3),
                Some(|_| 4),
                Some(|_| 5),
                Some(|_| 8),
                Some(|all| all - 1),
                Some(|all| all),
                Some(|all| all + 1),
                Some(|all| all * 2),
                Some(|_| 0x8000_0000),
                Some(|_| u32::MAX),
            ];
            for (row, size) in sizes.into_iter().enumerate() {
                let (mut o, mut look): (VitrumOptions, VitrumLook) =
                    (init(vitrum_options_init), init(vitrum_look_init));
                let (mut l, mut e) = (liquid(), effects());
                if let Some(size) = size {
                    for at in [&mut o.size, &mut look.size, &mut l.size, &mut e.size] {
                        *at = size(*at);
                    }
                }
                fn ptr<T>(null_it: bool, value: &T) -> *const T {
                    if null_it { null() } else { value }
                }
                let none = size.is_none();
                // SAFETY: null or live pointers; a too large size is refused unread.
                let (wanted, by_look, got_l, got_e) = unsafe {
                    (
                        vitrum_set_window_options(engine, hwnd, ptr(none, &o)),
                        vitrum_set_look(engine, ptr(none, &look), 0),
                        vitrum_set_liquid(engine, hwnd, ptr(none, &l)),
                        vitrum_set_effects(engine, hwnd, ptr(none, &e)),
                    )
                };
                assert_eq!((got_l, got_e), (wanted, wanted), "row {row} {hwnd:?}");
                if !hwnd.is_null() {
                    assert_eq!(got_l, by_look, "row {row}");
                }
                cases += 1;
            }
        }
    }
    assert_eq!(cases, 2 * 3 * 13);
    // SAFETY: from start, freed once.
    unsafe { vitrum_engine_free(live) };
}
