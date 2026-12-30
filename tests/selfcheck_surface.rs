//! Public behaviour of the glass relief type: names, ids and GPU bounds.

use std::f32::consts::TAU;
use vitrum::{GlassPattern, SurfaceRelief};

const TABLE: [(GlassPattern, &str); 11] = [
    (GlassPattern::Smooth, "smooth"),
    (GlassPattern::Fluted, "fluted"),
    (GlassPattern::Reeded, "reeded"),
    (GlassPattern::CrossReeded, "cross_reeded"),
    (GlassPattern::Prismatic, "prismatic"),
    (GlassPattern::Diamond, "diamond"),
    (GlassPattern::Hammered, "hammered"),
    (GlassPattern::Pebbled, "pebbled"),
    (GlassPattern::Seeded, "seeded"),
    (GlassPattern::Rain, "rain"),
    (GlassPattern::Antique, "antique"),
];

const HOSTILE: [f32; 17] = [
    f32::NAN,
    f32::INFINITY,
    f32::NEG_INFINITY,
    f32::MAX,
    f32::MIN,
    f32::MIN_POSITIVE,
    -1e-10,
    -1e-5,
    -360.0,
    -1.0,
    -0.0,
    0.0,
    0.5,
    1.0,
    359.999_97,
    360.0,
    1e30,
];

const FLAT: [f32; 4] = [0.0, 24.0, 0.0, 0.0];

fn bits(v: [f32; 4]) -> [u32; 4] {
    v.map(f32::to_bits)
}

#[test]
fn ids_names_and_order_match_the_table() {
    assert_eq!(GlassPattern::ALL, TABLE.map(|(p, _)| p));
    assert_eq!(GlassPattern::default(), GlassPattern::Smooth);
    for (id, (pattern, name)) in TABLE.into_iter().enumerate() {
        assert_eq!(pattern.id(), id as u32, "{name}");
        assert_eq!(pattern.name(), name);
        let bare = name.replace('_', "");
        let mut mixed = name.to_string();
        mixed[..1].make_ascii_uppercase();
        for text in [
            name.to_string(),
            name.to_ascii_uppercase(),
            mixed,
            bare.to_ascii_uppercase(),
            bare,
        ] {
            assert_eq!(GlassPattern::from_name(&text), Some(pattern), "{text:?}");
        }
    }
}

#[test]
fn other_names_are_rejected() {
    for text in [
        "",
        "_",
        "glass",
        "flute",
        "flutedd",
        "cross-reeded",
        "cross reeded",
        "cross__reeded",
        "crossree_ded",
        "_fluted",
        "flu_ted",
        " fluted",
        "fluted ",
        "fluted\0",
        "flûted",
        "ｒａｉｎ",
        "1",
    ] {
        assert_eq!(GlassPattern::from_name(text), None, "{text:?}");
    }
}

#[test]
fn constructors_keep_raw_values() {
    let smooth = SurfaceRelief::new(GlassPattern::Smooth, 24.0, 0.0, 0.0);
    assert_eq!(SurfaceRelief::SMOOTH, smooth);
    assert_eq!(SurfaceRelief::default(), smooth);
    let raw = SurfaceRelief::new(GlassPattern::Rain, -5.0, 9.0, 725.0);
    assert_eq!(
        (raw.pattern, raw.scale_px, raw.depth, raw.angle_deg),
        (GlassPattern::Rain, -5.0, 9.0, 725.0)
    );
}

#[test]
fn each_field_is_bounded() {
    let gpu = |scale, depth, angle| {
        SurfaceRelief::new(GlassPattern::Reeded, scale, depth, angle).to_gpu()
    };
    let (nan, inf) = (f32::NAN, f32::INFINITY);
    for (input, want) in [
        (nan, 24.0),
        (inf, 24.0),
        (-inf, 24.0),
        (f32::MIN, 4.0),
        (-1.0, 4.0),
        (0.0, 4.0),
        (4.0, 4.0),
        (37.5, 37.5),
        (400.0, 400.0),
        (401.0, 400.0),
        (f32::MAX, 400.0),
    ] {
        assert_eq!(gpu(input, 0.5, 0.0), [2.0, want, 0.5, 0.0], "scale {input}");
    }
    for (input, want) in [
        (f32::MIN_POSITIVE, f32::MIN_POSITIVE),
        (0.25, 0.25),
        (1.0, 1.0),
        (1.5, 1.0),
        (f32::MAX, 1.0),
    ] {
        assert_eq!(
            gpu(30.0, input, 0.0),
            [2.0, 30.0, want, 0.0],
            "depth {input}"
        );
    }
    for input in [nan, inf, -inf, f32::MIN, -1.0, -0.0, 0.0] {
        assert_eq!(bits(gpu(30.0, input, 90.0)), bits(FLAT), "depth {input}");
    }
    for (input, degrees) in [
        (nan, 0.0),
        (inf, 0.0),
        (-inf, 0.0),
        (0.0, 0.0),
        (-0.0, 0.0),
        (90.0, 90.0),
        (-90.0, 270.0),
        (360.0, 0.0),
        (-360.0, 0.0),
        (725.0, 5.0),
        (-1e-10, 0.0),
    ] {
        let got = gpu(30.0, 0.5, input)[3];
        let want = f32::to_radians(degrees);
        assert!((got - want).abs() < 1e-5, "angle {input}: {got} != {want}");
    }
}

#[test]
fn hostile_cross_product_stays_finite_and_in_range() {
    for pattern in GlassPattern::ALL {
        for scale in HOSTILE {
            for depth in HOSTILE {
                for angle in HOSTILE {
                    let relief = SurfaceRelief::new(pattern, scale, depth, angle);
                    let out = relief.to_gpu();
                    let flat =
                        pattern == GlassPattern::Smooth || !depth.is_finite() || depth <= 0.0;
                    if flat {
                        assert_eq!(bits(out), bits(FLAT), "{relief:?}");
                        continue;
                    }
                    assert_eq!(out[0], pattern.id() as f32, "{relief:?}");
                    assert!((4.0..=400.0).contains(&out[1]), "{relief:?} {out:?}");
                    assert!(out[2] > 0.0 && out[2] <= 1.0, "{relief:?} {out:?}");
                    assert!((0.0..TAU).contains(&out[3]), "{relief:?} {out:?}");
                    assert!(
                        out.iter().all(|v| v.is_sign_positive()),
                        "{relief:?} {out:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn every_case_mask_and_single_edit_of_a_name() {
    // The accepted set comes from the table above, not from the crate.
    let expected = |text: &str| {
        TABLE.into_iter().find_map(|(p, n)| {
            let lower = text.to_ascii_lowercase();
            (lower == n || lower == n.replace('_', "")).then_some(p)
        })
    };
    let mut cases = 0;
    for (pattern, name) in TABLE {
        for text in [name.to_string(), name.replace('_', "")] {
            for mask in 0..1_u32 << text.len() {
                let cased: String = text
                    .chars()
                    .enumerate()
                    .map(|(i, c)| {
                        if mask >> i & 1 == 1 {
                            c.to_ascii_uppercase()
                        } else {
                            c
                        }
                    })
                    .collect();
                assert_eq!(GlassPattern::from_name(&cased), Some(pattern), "{cased:?}");
                cases += 1;
            }
            let chars: Vec<char> = text.chars().collect();
            for at in 0..=chars.len() {
                let mut edits = Vec::new();
                for extra in ['_', '-', ' ', '\0', '\n', '\r', '\t', 'x', 'é', 'ſ', 'K'] {
                    let mut c = chars.clone();
                    c.insert(at, extra);
                    edits.push(c);
                }
                if at < chars.len() {
                    let mut deleted = chars.clone();
                    deleted.remove(at);
                    edits.push(deleted);
                    let mut doubled = chars.clone();
                    doubled.insert(at, chars[at]);
                    edits.push(doubled);
                }
                for edit in edits {
                    let s: String = edit.into_iter().collect();
                    assert_eq!(GlassPattern::from_name(&s), expected(&s), "{s:?}");
                    cases += 1;
                }
            }
        }
    }
    assert!(cases > 10_000, "{cases}");
    assert_eq!(GlassPattern::from_name(&"rain".repeat(100_000)), None);
}

#[test]
fn bit_pattern_sweep_matches_an_f64_oracle() {
    let around = |v: f32| (0..200).map(move |d| f32::from_bits(v.to_bits().wrapping_add(d) - 100));
    let edges = [4.0, 400.0, 1.0, 360.0, -360.0, 720.0, -720.0, -1e-5];
    let values: Vec<f32> = (0..=u32::MAX)
        .step_by(40_503)
        .map(f32::from_bits)
        .chain(edges.into_iter().flat_map(around))
        .chain((0..100).map(f32::from_bits))
        .chain((0..100).map(|b| f32::from_bits(b | 0x8000_0000)))
        .collect();
    assert!(values.len() > 100_000, "{}", values.len());

    let gpu = |s, d, a| SurfaceRelief::new(GlassPattern::Antique, s, d, a).to_gpu();
    for v in values {
        let finite = v.is_finite();

        let scale = if finite { v.clamp(4.0, 400.0) } else { 24.0 };
        assert_eq!(gpu(v, 0.5, 0.0), [10.0, scale, 0.5, 0.0], "scale {v:e}");

        let depth = if finite && v > 0.0 { v.min(1.0) } else { 0.0 };
        let want = if depth > 0.0 {
            [10.0, 30.0, depth, 0.0]
        } else {
            FLAT
        };
        assert_eq!(bits(gpu(30.0, v, 0.0)), bits(want), "depth {v:e}");

        let got = gpu(30.0, 0.5, v)[3];
        assert!(
            (0.0..TAU).contains(&got) && got.is_sign_positive(),
            "angle {v:e}: {got}"
        );
        let turn = std::f64::consts::TAU;
        let want = if finite {
            f64::from(v).rem_euclid(360.0).to_radians()
        } else {
            0.0
        };
        let gap = (f64::from(got) - want).abs();
        assert!(gap.min(turn - gap) < 1e-5, "angle {v:e}: {got} != {want}");
    }
}

#[test]
fn a_full_turn_changes_nothing() {
    let gpu = |a| SurfaceRelief::new(GlassPattern::Diamond, 32.0, 0.6, a).to_gpu();
    for step in -6000..6000 {
        let angle = step as f32 * 0.25;
        assert_eq!(bits(gpu(angle)), bits(gpu(angle + 360.0)), "{angle}");
    }
}

#[test]
fn raw_fields_keep_their_bits() {
    let odd = f32::from_bits(0xffc0_1234);
    let raw = SurfaceRelief::new(GlassPattern::Seeded, odd, -0.0, f32::NEG_INFINITY);
    assert_eq!(
        [raw.scale_px, raw.depth, raw.angle_deg].map(f32::to_bits),
        [odd, -0.0, f32::NEG_INFINITY].map(f32::to_bits)
    );
}
