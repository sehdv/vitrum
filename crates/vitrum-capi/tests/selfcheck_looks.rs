//! Looks, shapes, lenses and options, called as C would call them.

use std::ffi::{CStr, c_char, c_void};
use std::fmt::Debug;
use std::mem::size_of;
use std::ptr::{null, null_mut};

use vitrum::{
    CornerStyle, DropShadow, GlassOptions, GlassPattern, GlassPreset, GlassShape, LensSpec,
    LookParams, MAX_LENSES, QualityTier, SurfaceRelief, ToneMode,
};
use vitrum_capi::VitrumResult::{BadSize, BadValue, BadWindow, Null, Ok as Good, UnknownName};
use vitrum_capi::*;

/// No window has this handle.
const NO_WINDOW: *mut c_void = 0x7FFF_FFF0_usize as *mut c_void;
const JUNK: u8 = 0xAB;
const PTR: usize = size_of::<usize>();

struct Engine(*mut VitrumEngine);

impl Engine {
    fn start() -> Self {
        let mut out = null_mut();
        // SAFETY: `out` is a live local pointer.
        assert_eq!(unsafe { vitrum_engine_start(&mut out) }, Good);
        Self(out)
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        // SAFETY: from start, freed once.
        unsafe { vitrum_engine_free(self.0) };
    }
}

/// The struct an init writes, at today's size.
fn init<T>(f: unsafe extern "C" fn(*mut T, u32) -> VitrumResult) -> T {
    let mut out = std::mem::MaybeUninit::<T>::zeroed();
    // SAFETY: `out` holds a whole `T`; zero is valid for these plain structs.
    unsafe {
        assert_eq!(f(out.as_mut_ptr(), size_of::<T>() as u32), Good);
        out.assume_init()
    }
}

fn look() -> VitrumLook {
    init(vitrum_look_init)
}
fn shape() -> VitrumShape {
    init(vitrum_shape_init)
}
fn lens() -> VitrumLens {
    init(vitrum_lens_init)
}
fn options() -> VitrumOptions {
    init(vitrum_options_init)
}

/// A look with its own value in every field.
fn odd_look() -> (VitrumLook, LookParams) {
    let c = VitrumLook {
        size: size_of::<VitrumLook>() as u32,
        frost: 0.11,
        tint: 0.12,
        refraction: 0.13,
        dispersion: 0.14,
        saturation: 1.5,
        rim_light: 0.16,
        grain: 0.17,
        has_tint_color: 1,
        tint_color: [0.2, 0.3, 0.4],
        tone: 2,
        pattern: 5,
        pattern_scale: 33.0,
        pattern_depth: 0.6,
        pattern_angle: 45.0,
    };
    let rust = LookParams {
        frost: 0.11,
        tint: 0.12,
        refraction: 0.13,
        dispersion: 0.14,
        saturation: 1.5,
        rim_light: 0.16,
        grain: 0.17,
        tint_color: Some([0.2, 0.3, 0.4]),
        tone: ToneMode::Auto,
        surface: SurfaceRelief::new(GlassPattern::Diamond, 33.0, 0.6, 45.0),
    };
    (c, rust)
}

fn odd_shape() -> (VitrumShape, GlassShape) {
    let c = VitrumShape {
        size: size_of::<VitrumShape>() as u32,
        kind: 1,
        x: 1.0,
        y: 2.0,
        width: 300.0,
        height: 200.0,
        corner_radius: 7.0,
        squircle_power: 3.0,
    };
    let rust = GlassShape::RoundedRect {
        x: 1.0,
        y: 2.0,
        width: 300.0,
        height: 200.0,
        corner_radius_px: 7.0,
        corner_style: CornerStyle::Squircle(3.0),
    };
    (c, rust)
}

fn odd_lens() -> (VitrumLens, LensSpec) {
    let c = VitrumLens {
        size: size_of::<VitrumLens>() as u32,
        x: 1.0,
        y: 2.0,
        width: 3.0,
        height: 4.0,
        corner_radius: 5.0,
        opacity: 0.6,
        refraction_boost: 0.7,
        rim_boost: 0.8,
        tint_rgba: [0.1, 0.2, 0.3, 0.4],
    };
    let rust = LensSpec {
        x: 1.0,
        y: 2.0,
        width: 3.0,
        height: 4.0,
        corner_radius: 5.0,
        opacity: 0.6,
        refraction_boost: 0.7,
        rim_boost: 0.8,
        tint_rgba: [0.1, 0.2, 0.3, 0.4],
    };
    (c, rust)
}

#[test]
fn inits_are_the_rust_defaults() {
    let (l, s, n, o) = (look(), shape(), lens(), options());
    assert_eq!(l.size as usize, size_of::<VitrumLook>());
    assert_eq!(s.size as usize, size_of::<VitrumShape>());
    assert_eq!(n.size as usize, size_of::<VitrumLens>());
    assert_eq!(o.size as usize, size_of::<VitrumOptions>());
    assert!(o.look.is_null() && o.shape.is_null());
    // SAFETY: live local structs.
    unsafe {
        assert_eq!(read_look(&l), Ok(LookParams::default()));
        assert_eq!(read_shape(&s), Ok(GlassShape::default()));
        assert_eq!(read_lens(&n), Ok(LensSpec::capsule(0.0, 0.0, 1.0, 1.0)));
        assert_eq!(read_options(&o), Ok(GlassOptions::default()));
    }
}

#[test]
fn every_preset_survives_the_round_trip() {
    for (i, preset) in GlassPreset::ALL.into_iter().enumerate() {
        // SAFETY: the name is static text ending in 0.
        let name = unsafe { CStr::from_ptr(vitrum_preset_name(i as u32)) };
        let name = name.to_str().unwrap();
        for text in [name.to_string(), format!(" {} ", name.to_uppercase())] {
            let text = std::ffi::CString::new(text).unwrap();
            let mut out = look();
            let size = size_of::<VitrumLook>() as u32;
            // SAFETY: text and `out` are live locals.
            unsafe {
                assert_eq!(vitrum_look_preset(text.as_ptr(), &mut out, size), Good);
                assert_eq!(read_look(&out), Ok(LookParams::from_preset(preset)));
            }
        }
    }
}

#[test]
fn every_field_and_number_arrives() {
    let ((mut l, want_look), (mut s, want_shape)) = (odd_look(), odd_shape());
    let (n, want_lens) = odd_lens();
    let o = VitrumOptions {
        size: size_of::<VitrumOptions>() as u32,
        cursor_sheen: 0.9,
        look: &l,
        shape: &s,
        shadow_opacity: 0.5,
        shadow_blur: 11.0,
        shadow_offset_y: -3.0,
        quality: 2,
    };
    let want = GlassOptions {
        look: want_look,
        shape: want_shape,
        shadow: DropShadow {
            opacity: 0.5,
            blur_px: 11.0,
            offset_y_px: -3.0,
        },
        cursor_sheen: 0.9,
        quality: QualityTier::Ultra,
    };
    // SAFETY: every pointer is to a live local.
    unsafe {
        assert_eq!(read_look(&l), Ok(want_look));
        assert_eq!(read_shape(&s), Ok(want_shape));
        assert_eq!(read_lens(&n), Ok(want_lens));
        assert_eq!(read_options(&o), Ok(want));

        for (i, tone) in [ToneMode::Dark, ToneMode::Light, ToneMode::Auto]
            .into_iter()
            .enumerate()
        {
            l.tone = i as u32;
            assert_eq!(read_look(&l).map(|v| v.tone), Ok(tone));
        }
        for pattern in GlassPattern::ALL {
            l.pattern = pattern.id();
            assert_eq!(read_look(&l).map(|v| v.surface.pattern), Ok(pattern));
        }
        for flag in [1, 2, u32::MAX] {
            l.has_tint_color = flag;
            assert_eq!(
                read_look(&l).map(|v| v.tint_color),
                Ok(want_look.tint_color)
            );
        }
        l.has_tint_color = 0;
        assert_eq!(read_look(&l).map(|v| v.tint_color), Ok(None));
        let mut o = o;
        for (i, tier) in [
            QualityTier::Performance,
            QualityTier::Balanced,
            QualityTier::Ultra,
        ]
        .into_iter()
        .enumerate()
        {
            o.quality = i as u32;
            assert_eq!(read_options(&o).map(|v| v.quality), Ok(tier));
        }

        s.squircle_power = 0.0;
        assert!(matches!(
            read_shape(&s),
            Ok(GlassShape::RoundedRect {
                corner_style: CornerStyle::Circular,
                ..
            })
        ));
        s.kind = 0;
        assert_eq!(
            read_shape(&s),
            Ok(GlassShape::FullWindow {
                corner_radius_px: 7.0,
                corner_style: CornerStyle::Circular
            })
        );
        s.kind = 2;
        assert_eq!(
            read_shape(&s),
            Ok(GlassShape::Capsule {
                x: 1.0,
                y: 2.0,
                width: 300.0,
                height: 200.0
            })
        );
    }
}

/// Where a field ends, and how it changes the default when the app's struct holds it.
type Field<R> = (usize, fn(&mut R));

/// Reads `full` cut to every size, from a misaligned buffer with junk after it.
fn cut<C, R: Copy + PartialEq + Debug>(
    full: C,
    read: unsafe fn(*const C) -> Result<R, VitrumResult>,
    default: R,
    fields: &[Field<R>],
) {
    let today = size_of::<C>();
    for size in (0..=today + 8).chain([u32::MAX as usize]) {
        let mut buf = vec![JUNK; today + 16];
        let held = size.min(today);
        // SAFETY: `full` has `today` bytes and `buf` has room past offset 1.
        let got = unsafe {
            std::ptr::copy_nonoverlapping(
                (&raw const full).cast::<u8>(),
                buf[1..].as_mut_ptr(),
                held,
            );
            buf[1..5].copy_from_slice(&(size as u32).to_ne_bytes());
            read(buf[1..].as_ptr().cast())
        };
        if size < 4 || size > today {
            assert_eq!(got, Err(BadSize), "size {size}");
            continue;
        }
        let mut want = default;
        for (end, set) in fields {
            if *end <= size {
                set(&mut want);
            }
        }
        assert_eq!(got, Ok(want), "size {size}");
    }
}

fn relief(r: &mut LookParams) -> &mut SurfaceRelief {
    &mut r.surface
}

#[test]
fn a_smaller_struct_gives_only_its_whole_fields() {
    let (l, _) = odd_look();
    // The tint colour elements count one by one; the flag alone gives the default's zeros.
    cut(
        l,
        read_look,
        LookParams::default(),
        &[
            (8, |r| r.frost = 0.11),
            (12, |r| r.tint = 0.12),
            (16, |r| r.refraction = 0.13),
            (20, |r| r.dispersion = 0.14),
            (24, |r| r.saturation = 1.5),
            (28, |r| r.rim_light = 0.16),
            (32, |r| r.grain = 0.17),
            (36, |r| {
                r.tint_color = Some(LookParams::default().tint_color.unwrap_or_default())
            }),
            (40, |r| r.tint_color.as_mut().unwrap()[0] = 0.2),
            (44, |r| r.tint_color.as_mut().unwrap()[1] = 0.3),
            (48, |r| r.tint_color.as_mut().unwrap()[2] = 0.4),
            (52, |r| r.tone = ToneMode::Auto),
            (56, |r| relief(r).pattern = GlassPattern::Diamond),
            (60, |r| relief(r).scale_px = 33.0),
            (64, |r| relief(r).depth = 0.6),
            (68, |r| relief(r).angle_deg = 45.0),
        ],
    );

    let (n, _) = odd_lens();
    cut(
        n,
        read_lens,
        LensSpec::capsule(0.0, 0.0, 1.0, 1.0),
        &[
            (8, |r| r.x = 1.0),
            (12, |r| r.y = 2.0),
            (16, |r| r.width = 3.0),
            (20, |r| r.height = 4.0),
            (24, |r| r.corner_radius = 5.0),
            (28, |r| r.opacity = 0.6),
            (32, |r| r.refraction_boost = 0.7),
            (36, |r| r.rim_boost = 0.8),
            (40, |r| r.tint_rgba[0] = 0.1),
            (44, |r| r.tint_rgba[1] = 0.2),
            (48, |r| r.tint_rgba[2] = 0.3),
            (52, |r| r.tint_rgba[3] = 0.4),
        ],
    );

    // Kind, then the fields a full window shows.
    let (mut s, _) = odd_shape();
    s.kind = 0;
    cut(
        s,
        read_shape,
        GlassShape::default(),
        &[
            (28, |r| {
                if let GlassShape::FullWindow {
                    corner_radius_px, ..
                } = r
                {
                    *corner_radius_px = 7.0;
                }
            }),
            (32, |r| {
                if let GlassShape::FullWindow { corner_style, .. } = r {
                    *corner_style = CornerStyle::Squircle(3.0);
                }
            }),
        ],
    );

    let (l, want_look) = odd_look();
    let (s, want_shape) = odd_shape();
    let o = VitrumOptions {
        size: 0,
        cursor_sheen: 0.9,
        look: &l,
        shape: &s,
        shadow_opacity: 0.5,
        shadow_blur: 11.0,
        shadow_offset_y: -3.0,
        quality: 2,
    };
    let tail = 8 + 2 * PTR;
    // A pointer cut in half is not read.
    let fields: [Field<(GlassOptions, bool, bool)>; 7] = [
        (8, |r| r.0.cursor_sheen = 0.9),
        (8 + PTR, |r| r.1 = true),
        (8 + 2 * PTR, |r| r.2 = true),
        (tail + 4, |r| r.0.shadow.opacity = 0.5),
        (tail + 8, |r| r.0.shadow.blur_px = 11.0),
        (tail + 12, |r| r.0.shadow.offset_y_px = -3.0),
        (tail + 16, |r| r.0.quality = QualityTier::Ultra),
    ];
    for size in 4..=size_of::<VitrumOptions>() {
        let mut buf = vec![JUNK; size_of::<VitrumOptions>() + 16];
        // SAFETY: `o` has at least `size` bytes and `buf` has room past offset 1.
        let got = unsafe {
            std::ptr::copy_nonoverlapping((&raw const o).cast::<u8>(), buf[1..].as_mut_ptr(), size);
            buf[1..5].copy_from_slice(&(size as u32).to_ne_bytes());
            read_options(buf[1..].as_ptr().cast())
        };
        let mut want = (GlassOptions::default(), false, false);
        for (end, set) in &fields {
            if *end <= size {
                set(&mut want);
            }
        }
        if want.1 {
            want.0.look = want_look;
        }
        if want.2 {
            want.0.shape = want_shape;
        }
        assert_eq!(got, Ok(want.0), "size {size}");
    }
    for size in [0, 3, size_of::<VitrumOptions>() as u32 + 1, u32::MAX] {
        let o = VitrumOptions { size, ..o };
        // SAFETY: live local.
        assert_eq!(unsafe { read_options(&o) }, Err(BadSize), "size {size}");
    }
}

#[test]
fn nested_structs_follow_the_same_rules() {
    let ((mut l, _), (mut s, _)) = (odd_look(), odd_shape());
    let with = |l: &VitrumLook, s: &VitrumShape| {
        let o = VitrumOptions {
            look: l,
            shape: s,
            ..options()
        };
        // SAFETY: live locals.
        unsafe { read_options(&o) }
    };
    l.size = 8;
    let got = with(&l, &s).unwrap();
    assert_eq!(got.look.frost, 0.11);
    assert_eq!(got.look.tint, LookParams::default().tint);
    for bad in [0, 3, 1000] {
        l.size = bad;
        assert_eq!(with(&l, &s), Err(BadSize));
        l.size = 8;
        s.size = bad;
        assert_eq!(with(&l, &s), Err(BadSize));
        s.size = 32;
    }
}

/// Calls a writer with every size on a buffer of junk.
fn writes<T>(f: impl Fn(*mut T, u32) -> VitrumResult) {
    let today = size_of::<T>();
    let mut full = vec![0_u8; today];
    assert_eq!(f(full.as_mut_ptr().cast(), today as u32), Good);
    for size in (0..=today + 8).chain([u32::MAX as usize]) {
        let mut buf = vec![JUNK; today + 16];
        let got = f(buf[1..].as_mut_ptr().cast(), size as u32);
        let mut want = vec![JUNK; today + 16];
        if size < 4 {
            assert_eq!(got, BadSize, "size {size}");
        } else {
            assert_eq!(got, Good, "size {size}");
            let n = size.min(today);
            want[1..=n].copy_from_slice(&full[..n]);
            want[1..5].copy_from_slice(&(n as u32).to_ne_bytes());
        }
        assert_eq!(buf, want, "size {size}");
    }
    assert_eq!(f(null_mut(), today as u32), Null);
}

#[test]
fn writers_stay_inside_the_size_given() {
    // SAFETY (all): every buffer handed over is at least as long as the size says, or as
    // long as today's struct.
    writes::<VitrumLook>(|p, n| unsafe { vitrum_look_init(p, n) });
    writes::<VitrumShape>(|p, n| unsafe { vitrum_shape_init(p, n) });
    writes::<VitrumLens>(|p, n| unsafe { vitrum_lens_init(p, n) });
    writes::<VitrumOptions>(|p, n| unsafe { vitrum_options_init(p, n) });
    writes::<VitrumLook>(|p, n| unsafe { vitrum_look_preset(c"cobalt".as_ptr(), p, n) });
}

#[test]
fn a_bad_preset_name_writes_nothing() {
    let size = size_of::<VitrumLook>() as u32;
    let cases: [(*const c_char, VitrumResult); 4] = [
        (null(), Null),
        (c"nope".as_ptr(), UnknownName),
        (c"".as_ptr(), UnknownName),
        (c"\xFF".as_ptr(), UnknownName),
    ];
    for (name, want) in cases {
        let mut out = odd_look().0;
        // SAFETY: null or static text; `out` is a local.
        unsafe {
            assert_eq!(vitrum_look_preset(name, &mut out, size), want);
            assert_eq!(read_look(&out), Ok(odd_look().1));
        }
    }
}

#[test]
fn engine_calls_check_their_input_and_keep_working() {
    let engine = Engine::start();
    let e = engine.0;
    let w = NO_WINDOW;
    let (l, s, n, o) = (look(), shape(), lens(), options());
    let bad_looks = [
        (VitrumLook { tone: 3, ..l }, BadValue),
        (
            VitrumLook {
                tone: u32::MAX,
                ..l
            },
            BadValue,
        ),
        (VitrumLook { pattern: 11, ..l }, BadValue),
        (
            VitrumLook {
                pattern: u32::MAX,
                ..l
            },
            BadValue,
        ),
        (VitrumLook { size: 0, ..l }, BadSize),
    ];
    let bad_shapes = [3, u32::MAX].map(|kind| VitrumShape { kind, ..s });
    let mut bad_options = vec![
        (VitrumOptions { quality: 3, ..o }, BadValue),
        (
            VitrumOptions {
                quality: u32::MAX,
                ..o
            },
            BadValue,
        ),
        (
            VitrumOptions {
                size: o.size + 1,
                ..o
            },
            BadSize,
        ),
    ];
    for (bad, want) in &bad_looks {
        bad_options.push((VitrumOptions { look: bad, ..o }, *want));
    }
    for bad in &bad_shapes {
        bad_options.push((VitrumOptions { shape: bad, ..o }, BadValue));
    }
    // SAFETY: the engine is live and every pointer is null or to a live local.
    unsafe {
        for animate in [0, 1, u32::MAX] {
            assert_eq!(vitrum_set_look(e, &l, animate), Good);
            assert_eq!(vitrum_set_lens(e, w, 0, &n, animate), Good);
            assert_eq!(
                vitrum_set_lens(e, w, MAX_LENSES as u32 - 1, &n, animate),
                Good
            );
            assert_eq!(vitrum_set_lens(e, w, 0, null(), animate), Good);
            for slot in [MAX_LENSES as u32, u32::MAX] {
                assert_eq!(vitrum_set_lens(e, w, slot, &n, animate), BadValue);
                assert_eq!(vitrum_set_lens(e, w, slot, null(), animate), BadValue);
            }
        }
        for (bad, want) in &bad_looks {
            assert_eq!(vitrum_set_look(e, bad, 0), *want);
        }
        for (bad, want) in &bad_options {
            assert_eq!(vitrum_attach_with(e, w, bad), *want);
            assert_eq!(vitrum_set_window_options(e, w, bad), *want);
        }
        let short = VitrumLens { size: 3, ..n };
        assert_eq!(vitrum_set_lens(e, w, 0, &short, 0), BadSize);

        assert_eq!(vitrum_set_look(null_mut(), &l, 0), Null);
        assert_eq!(vitrum_set_look(e, null(), 0), Null);
        assert_eq!(vitrum_attach_with(null_mut(), w, &o), Null);
        assert_eq!(vitrum_attach_with(e, w, null()), Null);
        assert_eq!(vitrum_attach_with(e, null_mut(), &o), BadWindow);
        assert_eq!(vitrum_set_window_options(null_mut(), w, &o), Null);
        assert_eq!(vitrum_set_window_options(e, w, null()), Null);
        assert_eq!(vitrum_set_window_options(e, null_mut(), &o), BadWindow);
        assert_eq!(vitrum_set_lens(null_mut(), w, 0, &n, 0), Null);
        assert_eq!(vitrum_set_lens(e, null_mut(), 0, &n, 0), BadWindow);

        assert_eq!(vitrum_attach_with(e, w, &o), Good);
        assert_eq!(vitrum_set_window_options(e, w, &o), Good);
        assert_eq!(vitrum_set_look(e, &l, 1), Good);
    }
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn VirtualAlloc(addr: *mut c_void, size: usize, kind: u32, protect: u32) -> *mut u8;
    fn VirtualProtect(addr: *mut c_void, size: usize, protect: u32, old: *mut u32) -> i32;
}

/// A page followed by one that faults on any access, so a read or write past a buffer crashes.
struct Edge(*mut u8);

impl Edge {
    fn new() -> Self {
        let mut old = 0;
        // SAFETY: two fresh pages (commit and reserve, read-write); the second loses access.
        unsafe {
            let base = VirtualAlloc(null_mut(), 8192, 0x3000, 4);
            assert!(!base.is_null());
            let end = base.add(4096);
            assert_ne!(VirtualProtect(end.cast(), 4096, 1, &mut old), 0);
            Self(end)
        }
    }

    /// A buffer of `len` bytes that ends at the faulting page.
    fn at(&self, len: usize) -> *mut u8 {
        assert!(len <= 4096);
        // SAFETY: inside the first page.
        unsafe { self.0.sub(len) }
    }
}

/// The first `len` bytes of `full` against the edge, saying `size`.
fn place<C>(edge: &Edge, full: &C, len: usize, size: usize) -> *const C {
    let p = edge.at(len);
    // SAFETY: `p` takes `len` bytes, at least 4, and `full` has at least as many as copied.
    unsafe {
        std::ptr::write_bytes(p, JUNK, len);
        std::ptr::copy_nonoverlapping(
            std::ptr::from_ref(full).cast::<u8>(),
            p,
            len.min(size_of::<C>()),
        );
        p.cast::<u32>().write_unaligned(size as u32);
    }
    p.cast()
}

fn never_reads_past<C, R>(full: C, read: unsafe fn(*const C) -> Result<R, VitrumResult>) {
    let edge = Edge::new();
    let today = size_of::<C>();
    let mut ran = 0;
    for size in (0..=today + 8).chain([4096, u32::MAX as usize]) {
        let known = (4..=today).contains(&size);
        // A refused struct may be only its size field.
        let p = place(&edge, &full, if known { size } else { 4 }, size);
        // SAFETY: readable for the size it says, or refused before more than 4 bytes.
        let got = unsafe { read(p) };
        assert_eq!(got.is_ok(), known, "size {size}");
        ran += 1;
    }
    assert_eq!(ran, today + 11);
}

#[test]
fn readers_never_touch_past_the_size() {
    let ((l, _), (s, _), (n, _)) = (odd_look(), odd_shape(), odd_lens());
    never_reads_past(l, read_look);
    never_reads_past(s, read_shape);
    never_reads_past(n, read_lens);
    never_reads_past(options(), read_options);
    let full = VitrumOptions {
        look: &l,
        shape: &s,
        ..options()
    };
    never_reads_past(full, read_options);

    // The nested structs too, cut at every size.
    let (a, b) = (Edge::new(), Edge::new());
    for i in 4..=size_of::<VitrumLook>() {
        let j = 4 + i % (size_of::<VitrumShape>() - 3);
        let o = VitrumOptions {
            look: place(&a, &l, i, i),
            shape: place(&b, &s, j, j),
            ..options()
        };
        // SAFETY: each nested struct is readable for its own size.
        assert!(unsafe { read_options(&o) }.is_ok(), "look {i}, shape {j}");
    }
}

fn never_writes_past<T>(f: impl Fn(*mut T, u32) -> VitrumResult) {
    let edge = Edge::new();
    for size in (0..=size_of::<T>() + 8).chain([4096, u32::MAX as usize]) {
        // Below 4 nothing may be written, so there is no room at all.
        let room = if size < 4 {
            0
        } else {
            size.min(size_of::<T>())
        };
        let got = f(edge.at(room).cast(), size as u32);
        assert_eq!(got, if size < 4 { BadSize } else { Good }, "size {size}");
    }
}

#[test]
fn writers_never_touch_past_the_size() {
    // SAFETY (all): each buffer has room for what the writer may write.
    never_writes_past::<VitrumLook>(|p, n| unsafe { vitrum_look_init(p, n) });
    never_writes_past::<VitrumShape>(|p, n| unsafe { vitrum_shape_init(p, n) });
    never_writes_past::<VitrumLens>(|p, n| unsafe { vitrum_lens_init(p, n) });
    never_writes_past::<VitrumOptions>(|p, n| unsafe { vitrum_options_init(p, n) });
    never_writes_past::<VitrumLook>(|p, n| unsafe { vitrum_look_preset(c"opal".as_ptr(), p, n) });
}

/// `read` accepts exactly the numbers below `all.len()`, each giving its own entry.
fn numbers<V: PartialEq + Debug>(all: &[V], read: impl Fn(u32) -> Result<V, VitrumResult>) {
    let high = [
        1 << 16,
        (1 << 16) + 1,
        1 << 31,
        (1 << 31) + 1,
        u32::MAX - 1,
        u32::MAX,
    ];
    let mut accepted = 0;
    for n in (0..=600).chain(high) {
        match all.get(n as usize) {
            Some(want) => {
                assert_eq!(read(n).as_ref(), Ok(want), "number {n}");
                accepted += 1;
            }
            None => assert_eq!(read(n), Err(BadValue), "number {n}"),
        }
    }
    assert_eq!(accepted, all.len());
}

#[test]
fn only_known_numbers_are_accepted() {
    let tones = [ToneMode::Dark, ToneMode::Light, ToneMode::Auto];
    let tiers = [
        QualityTier::Performance,
        QualityTier::Balanced,
        QualityTier::Ultra,
    ];
    let (l, s, o) = (look(), shape(), options());
    // SAFETY (all): live locals.
    numbers(&tones, |tone| unsafe {
        read_look(&VitrumLook { tone, ..l }).map(|v| v.tone)
    });
    numbers(&GlassPattern::ALL, |pattern| unsafe {
        read_look(&VitrumLook { pattern, ..l }).map(|v| v.surface.pattern)
    });
    numbers(&tiers, |quality| unsafe {
        read_options(&VitrumOptions { quality, ..o }).map(|v| v.quality)
    });
    numbers(&[0, 1, 2], |kind| unsafe {
        read_shape(&VitrumShape { kind, ..s }).map(|v| match v {
            GlassShape::FullWindow { .. } => 0,
            GlassShape::RoundedRect { .. } => 1,
            GlassShape::Capsule { .. } => 2,
        })
    });
}

#[test]
fn each_c_constant_means_its_namesake() {
    use GlassPattern as G;
    use VitrumPattern as P;
    let (l, s, o) = (look(), shape(), options());
    let patterns = [
        (P::Smooth, G::Smooth),
        (P::Fluted, G::Fluted),
        (P::Reeded, G::Reeded),
        (P::CrossReeded, G::CrossReeded),
        (P::Prismatic, G::Prismatic),
        (P::Diamond, G::Diamond),
        (P::Hammered, G::Hammered),
        (P::Pebbled, G::Pebbled),
        (P::Seeded, G::Seeded),
        (P::Rain, G::Rain),
        (P::Antique, G::Antique),
    ];
    assert_eq!(patterns.len(), G::ALL.len());
    // SAFETY (all): live locals.
    for (c, want) in patterns {
        let l = VitrumLook {
            pattern: c as u32,
            ..l
        };
        assert_eq!(unsafe { read_look(&l) }.unwrap().surface.pattern, want);
    }
    for (c, want) in [
        (VitrumTone::Dark, ToneMode::Dark),
        (VitrumTone::Light, ToneMode::Light),
        (VitrumTone::Auto, ToneMode::Auto),
    ] {
        let l = VitrumLook {
            tone: c as u32,
            ..l
        };
        assert_eq!(unsafe { read_look(&l) }.unwrap().tone, want);
    }
    for (c, want) in [
        (VitrumQuality::Performance, QualityTier::Performance),
        (VitrumQuality::Balanced, QualityTier::Balanced),
        (VitrumQuality::Ultra, QualityTier::Ultra),
    ] {
        let o = VitrumOptions {
            quality: c as u32,
            ..o
        };
        assert_eq!(unsafe { read_options(&o) }.unwrap().quality, want);
    }
    for (c, want) in [
        (VitrumShapeKind::FullWindow, "FullWindow"),
        (VitrumShapeKind::RoundedRect, "RoundedRect"),
        (VitrumShapeKind::Capsule, "Capsule"),
    ] {
        let s = VitrumShape {
            kind: c as u32,
            ..s
        };
        let got = format!("{:?}", unsafe { read_shape(&s) }.unwrap());
        assert!(got.starts_with(want), "{got}");
    }
}

#[test]
fn floats_pass_through_untouched() {
    let values = [
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
        -0.0,
        0.0,
        f32::MIN_POSITIVE / 2.0,
        f32::MAX,
        -7.5,
    ];
    for v in values {
        let (mut l, mut s, mut n, mut o) = (look(), shape(), lens(), options());
        (l.frost, l.tint, l.refraction, l.dispersion) = (v, v, v, v);
        (l.saturation, l.rim_light, l.grain) = (v, v, v);
        (l.has_tint_color, l.tint_color) = (1, [v; 3]);
        (l.pattern_scale, l.pattern_depth, l.pattern_angle) = (v, v, v);
        (s.kind, s.x, s.y, s.width, s.height) = (1, v, v, v, v);
        (s.corner_radius, s.squircle_power) = (v, v);
        (n.x, n.y, n.width, n.height, n.corner_radius) = (v, v, v, v, v);
        (n.opacity, n.refraction_boost, n.rim_boost, n.tint_rgba) = (v, v, v, [v; 4]);
        (
            o.cursor_sheen,
            o.shadow_opacity,
            o.shadow_blur,
            o.shadow_offset_y,
        ) = (v, v, v, v);
        o.look = &l;
        o.shape = &s;
        let want_look = LookParams {
            frost: v,
            tint: v,
            refraction: v,
            dispersion: v,
            saturation: v,
            rim_light: v,
            grain: v,
            tint_color: Some([v; 3]),
            tone: ToneMode::Dark,
            surface: SurfaceRelief::new(GlassPattern::Smooth, v, v, v),
        };
        let want_shape = GlassShape::RoundedRect {
            x: v,
            y: v,
            width: v,
            height: v,
            corner_radius_px: v,
            corner_style: if v == 0.0 {
                CornerStyle::Circular
            } else {
                CornerStyle::Squircle(v)
            },
        };
        let want_lens = LensSpec {
            x: v,
            y: v,
            width: v,
            height: v,
            corner_radius: v,
            opacity: v,
            refraction_boost: v,
            rim_boost: v,
            tint_rgba: [v; 4],
        };
        let want_options = GlassOptions {
            look: want_look,
            shape: want_shape,
            shadow: DropShadow {
                opacity: v,
                blur_px: v,
                offset_y_px: v,
            },
            cursor_sheen: v,
            quality: QualityTier::Balanced,
        };
        // Compared as text: NaN is not equal to itself, and -0.0 must stay -0.0.
        // SAFETY: live locals.
        unsafe {
            let same = |got: String, want: String| assert_eq!(got, want, "value {v:?}");
            same(format!("{:?}", read_look(&l)), format!("Ok({want_look:?})"));
            same(
                format!("{:?}", read_shape(&s)),
                format!("Ok({want_shape:?})"),
            );
            same(format!("{:?}", read_lens(&n)), format!("Ok({want_lens:?})"));
            same(
                format!("{:?}", read_options(&o)),
                format!("Ok({want_options:?})"),
            );
        }
    }
}

/// The preset call takes exactly the names that `vitrum_attach` takes.
#[test]
fn preset_names_match_as_attach_does() {
    let engine = Engine::start();
    let size = size_of::<VitrumLook>() as u32;
    let mut names = vec!["\u{e9}".to_string(), "x".repeat(100_000)];
    for i in 0..GlassPreset::ALL.len() {
        // SAFETY: static text ending in 0.
        let name = unsafe { CStr::from_ptr(vitrum_preset_name(i as u32)) };
        let name = name.to_str().unwrap();
        names.extend([
            name.to_string(),
            name.to_uppercase(),
            format!("\t{name}\r\n"),
            name.replace('_', ""),
            name.replace('_', " "),
            format!("{name}_"),
            name[1..].to_string(),
        ]);
    }
    assert_eq!(names.len(), 2 + 7 * GlassPreset::ALL.len());
    for name in names {
        let text = std::ffi::CString::new(name.clone()).unwrap();
        let mut out = odd_look().0;
        // SAFETY: the engine is live; text and `out` are live locals.
        unsafe {
            let attach = vitrum_attach(engine.0, NO_WINDOW, text.as_ptr());
            let got = vitrum_look_preset(text.as_ptr(), &mut out, size);
            assert_eq!(got, attach, "{name:?}");
            if got != Good {
                assert_eq!(read_look(&out), Ok(odd_look().1), "{name:?}");
            }
        }
    }
}
