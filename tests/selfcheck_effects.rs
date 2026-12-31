use vitrum::{GlassEffects, GpuEffects};

const NAN: f32 = f32::NAN;
const INF: f32 = f32::INFINITY;

type Get = fn(&GlassEffects) -> f32;
type Set = fn(&mut GlassEffects, f32);

/// Name, default, lowest, highest, getter, setter.
const FIELDS: [(&str, f32, f32, f32, Get, Set); 6] = [
    ("film", 0.0, 0.0, 1.0, |e| e.film, |e, v| e.film = v),
    (
        "film_nm",
        420.0,
        80.0,
        1200.0,
        |e| e.film_nm,
        |e, v| e.film_nm = v,
    ),
    (
        "film_variation",
        0.35,
        0.0,
        1.0,
        |e| e.film_variation,
        |e, v| e.film_variation = v,
    ),
    (
        "caustics",
        0.0,
        0.0,
        1.0,
        |e| e.caustics,
        |e, v| e.caustics = v,
    ),
    (
        "caustic_scale_px",
        140.0,
        24.0,
        800.0,
        |e| e.caustic_scale_px,
        |e, v| e.caustic_scale_px = v,
    ),
    ("speed", 0.0, 0.0, 4.0, |e| e.speed, |e, v| e.speed = v),
];

fn with(set: Set, v: f32) -> GlassEffects {
    let mut e = GlassEffects::default();
    set(&mut e, v);
    e
}

#[test]
fn default_values() {
    let d = GlassEffects::default();
    for (name, default, _, _, get, _) in FIELDS {
        assert_eq!(get(&d), default, "{name}");
    }
    assert!(!d.grain_motion);
    assert_eq!(d.sanitized(), d);
}

#[test]
fn every_field_is_bounded_and_non_finite_gives_the_default() {
    for (name, default, lo, hi, get, set) in FIELDS {
        let mid = (lo + hi) / 2.0;
        for (input, want) in [
            (lo, lo),
            (mid, mid),
            (hi, hi),
            (lo - 0.5, lo),
            (hi + 0.5, hi),
            (f32::MIN, lo),
            (f32::MAX, hi),
            (NAN, default),
            (INF, default),
            (-INF, default),
        ] {
            let s = with(set, input).sanitized();
            assert_eq!(get(&s), want, "{name} from {input}");
            assert_eq!(s.sanitized(), s);
            // No other field moves.
            let mut others = GlassEffects::default();
            set(&mut others, want);
            assert_eq!(s, others, "{name} from {input}");
        }
    }
    let grain = GlassEffects {
        grain_motion: true,
        ..Default::default()
    };
    assert!(grain.sanitized().grain_motion);
}

#[test]
fn ready_made_sets() {
    let d = GlassEffects::default();
    let film = |film, film_nm, film_variation| GlassEffects {
        film,
        film_nm,
        film_variation,
        ..d
    };
    let want = [
        ("pearl", GlassEffects::PEARL, film(0.45, 420.0, 0.2)),
        ("soap_film", GlassEffects::SOAP_FILM, film(0.7, 520.0, 0.6)),
        ("oil_slick", GlassEffects::OIL_SLICK, film(0.9, 800.0, 1.0)),
        (
            "pool",
            GlassEffects::POOL,
            GlassEffects { caustics: 0.6, ..d },
        ),
        (
            "film_grain",
            GlassEffects::FILM_GRAIN,
            GlassEffects {
                grain_motion: true,
                ..d
            },
        ),
    ];
    assert_eq!(GlassEffects::ALL_NAMED.len(), want.len());
    for ((name, set, values), named) in want.into_iter().zip(GlassEffects::ALL_NAMED) {
        assert_eq!(named, (name, set));
        assert_eq!(set, values, "{name}");
        assert_eq!(set.sanitized(), set, "{name}");
        assert_eq!(set.speed, 0.0, "{name}");
        assert_eq!(set.grain_motion, name == "film_grain");
        assert!(set.is_visible(), "{name}");
        assert_eq!(set.moving(1.5), GlassEffects { speed: 1.5, ..set });
    }
}

#[test]
fn visibility_follows_the_sanitized_strengths() {
    let d = GlassEffects::default();
    let none: [fn(f32) -> GlassEffects; 2] = [
        |v| GlassEffects {
            film: v,
            ..Default::default()
        },
        |v| GlassEffects {
            caustics: v,
            ..Default::default()
        },
    ];
    for make in none {
        assert!(make(0.001).is_visible());
        assert!(make(9.0).is_visible());
        for v in [0.0, -1.0, NAN, INF] {
            assert!(!make(v).is_visible(), "{v}");
        }
    }
    assert!(!d.is_visible());
    assert!(!d.moving(4.0).is_visible());
}

#[test]
fn shader_block() {
    assert_eq!(size_of::<GpuEffects>(), 32);
    let g = GpuEffects::default();
    assert_eq!(g.film, [0.0, 420.0, 0.35, 0.0]);
    assert_eq!(g.light, [0.0, 140.0, 0.0, 0.0]);
}

/// Every mix of odd values over all fields at once.
#[test]
fn any_mix_of_inputs_gives_bounded_and_stable_values() {
    const ODD: [f32; 10] = [
        NAN,
        INF,
        -INF,
        f32::MIN,
        -1.0,
        -0.0,
        f32::MIN_POSITIVE,
        1.0,
        100.0,
        f32::MAX,
    ];
    let n = ODD.len();
    let mut cases = 0;
    for code in 0..n.pow(FIELDS.len() as u32) {
        let mut e = GlassEffects::default();
        let mut rest = code;
        for (.., set) in FIELDS {
            set(&mut e, ODD[rest % n]);
            rest /= n;
        }
        for grain_motion in [false, true] {
            e.grain_motion = grain_motion;
            let s = e.sanitized();
            for (name, default, lo, hi, get, _) in FIELDS {
                let (raw, got) = (get(&e), get(&s));
                let want = if raw.is_finite() {
                    raw.max(lo).min(hi)
                } else {
                    default
                };
                assert_eq!(got, want, "{name} of {e:?}");
            }
            assert_eq!(s.grain_motion, grain_motion);
            assert_eq!(s.sanitized(), s);
            assert_eq!(
                e.is_visible(),
                s.film > 0.0 || s.caustics > 0.0 || grain_motion
            );
            cases += 1;
        }
    }
    assert_eq!(cases, 2_000_000);
}
