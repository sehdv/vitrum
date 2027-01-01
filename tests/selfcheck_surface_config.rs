//! Self-checks: a look's relief and the preset names survive the text format.

use vitrum::{
    GlassPattern, GlassPreset, LookParams, SurfaceRelief, format_look_config, parse_look_config,
};

const KEYS: [&str; 4] = ["pattern", "pattern_scale", "pattern_depth", "pattern_angle"];

fn with_surface(surface: SurfaceRelief) -> LookParams {
    LookParams {
        surface,
        ..LookParams::default()
    }
}

fn pattern_lines(text: &str) -> Vec<&str> {
    text.lines().filter(|l| l.starts_with("pattern")).collect()
}

#[test]
fn every_preset_round_trips_exactly() {
    for preset in GlassPreset::ALL {
        let look = LookParams::from_preset(preset);
        let text = format_look_config(&look);
        assert_eq!(parse_look_config(&text), look, "{preset:?}\n{text}");
    }
}

#[test]
fn every_pattern_writes_four_keys_and_round_trips() {
    let fields = [
        (37.125, 0.375, 45.5),
        (4.0, 0.0, -90.25),
        (400.0, 1.0, 359.999),
        (1234.5678, -2.5, 720.0),
    ];
    for pattern in GlassPattern::ALL.into_iter().skip(1) {
        for (scale, depth, angle) in fields {
            let text = format_look_config(&with_surface(SurfaceRelief::new(
                pattern, scale, depth, angle,
            )));
            let expected = [
                format!("pattern = \"{}\"", pattern.name()),
                format!("pattern_scale = {scale:.3}"),
                format!("pattern_depth = {depth:.3}"),
                format!("pattern_angle = {angle:.3}"),
            ];
            assert_eq!(pattern_lines(&text), expected);
            let parsed = parse_look_config(&text).surface;
            assert_eq!(parsed.pattern, pattern);
            assert!((parsed.scale_px - scale).abs() < 0.0006, "{parsed:?}");
            assert!((parsed.depth - depth).abs() < 0.0006, "{parsed:?}");
            assert!((parsed.angle_deg - angle).abs() < 0.0006, "{parsed:?}");
        }
    }
}

#[test]
fn smooth_writes_no_pattern_keys() {
    for surface in [
        SurfaceRelief::SMOOTH,
        SurfaceRelief::new(GlassPattern::Smooth, 80.0, 0.9, 30.0),
        SurfaceRelief::new(GlassPattern::Smooth, f32::NAN, f32::INFINITY, -1.0),
    ] {
        let text = format_look_config(&with_surface(surface));
        assert!(pattern_lines(&text).is_empty(), "{text}");
    }
}

#[test]
fn malformed_values_leave_the_field_unchanged() {
    let base = LookParams::from_preset(GlassPreset::Reeded);
    let numbers = [
        "abc", "", "\"\"", "NaN", "inf", "-inf", "infinity", "1e999", "1,5", "[1.0]",
    ];
    let names = ["glass", "", "\"\"", "fluted2", "cross reeded", "3"];
    for key in KEYS {
        let values: &[&str] = if key == "pattern" { &names } else { &numbers };
        for value in values {
            let text = format!("preset = \"reeded\"\n{key} = {value}\n");
            assert_eq!(parse_look_config(&text), base, "{text}");
        }
    }
}

#[test]
fn pattern_names_ignore_case_quotes_and_underscores() {
    for value in [
        "cross_reeded",
        "crossreeded",
        "\"CrossReeded\"",
        "CROSS_REEDED # c",
    ] {
        let parsed = parse_look_config(&format!("pattern = {value}"));
        assert_eq!(parsed.surface.pattern, GlassPattern::CrossReeded, "{value}");
    }
}

#[test]
fn keys_apply_in_file_order_after_a_preset() {
    let surface = |text: &str| parse_look_config(text).surface;
    let fluted = LookParams::from_preset(GlassPreset::Fluted).surface;

    let smoothed = surface("preset = \"fluted\"\npattern = \"smooth\"");
    assert_eq!(smoothed.pattern, GlassPattern::Smooth);
    assert_eq!(smoothed.to_gpu(), SurfaceRelief::SMOOTH.to_gpu());

    assert_eq!(surface("pattern = \"smooth\"\npreset = \"fluted\""), fluted);
    assert_eq!(
        surface(
            "pattern = rain\npattern_scale = 90\npattern_depth = 1\npattern_angle = 9\npreset = fluted"
        ),
        fluted
    );
    assert_eq!(
        surface("preset = fluted\npattern_angle = 15\npattern_angle = 30"),
        SurfaceRelief {
            angle_deg: 30.0,
            ..fluted
        }
    );
}

#[test]
fn new_preset_names_parse_with_and_without_underscores() {
    // The ten older presets are the start of `ALL`.
    let new = &GlassPreset::ALL[10..];
    assert_eq!(new.len(), 13);
    for &preset in new {
        let plain = format!("{preset:?}");
        let mut snake = String::new();
        for c in plain.chars() {
            if c.is_ascii_uppercase() && !snake.is_empty() {
                snake.push('_');
            }
            snake.push(c.to_ascii_lowercase());
        }
        for name in [&plain, &snake] {
            for name in [name.to_ascii_lowercase(), name.to_ascii_uppercase()] {
                let parsed = parse_look_config(&format!("preset = \"{name}\""));
                assert_eq!(parsed, LookParams::from_preset(preset), "{name}");
            }
        }
    }
    assert_eq!(
        parse_look_config("preset = \"granite\""),
        LookParams::default()
    );
}

#[test]
fn text_without_pattern_keys_parses_as_before() {
    let text = "frost = 0.720\ntint = 0.320\nrefraction = 0.380\ndispersion = 0.180\n\
                saturation = 1.180\nrim_light = 0.480\ngrain = 0.040\ntone = \"auto\"\n\
                tint_color = [0.125, 0.250, 0.500]\n";
    let parsed = parse_look_config(text);
    assert_eq!(parsed.surface, SurfaceRelief::SMOOTH);
    assert_eq!(format_look_config(&parsed), text);
}

#[test]
fn finite_out_of_range_numbers_are_stored_raw() {
    let parsed = parse_look_config("pattern_scale = -5\npattern_depth = 9\npattern_angle = 1e9");
    assert_eq!(
        parsed.surface,
        SurfaceRelief::new(GlassPattern::Smooth, -5.0, 9.0, 1e9)
    );
}

/// Every combination of key, value, separator, line ending and trailing text. A value the
/// format does not accept must change nothing, and no input may produce a non-finite number.
#[test]
fn hostile_lines_never_break_the_look() {
    let base = LookParams::from_preset(GlassPreset::Reeded);
    let huge = "9".repeat(10_000);
    let junk = [
        "",
        "=",
        "==",
        "\"",
        "nan",
        "-NaN",
        "+inf",
        "1e39",
        "-1e39",
        "0x10",
        "1 2",
        "fluted = 1",
        "flut ed",
        "cross-reeded",
        "préset",
        "ｆｌｕｔｅｄ",
        "\u{0}",
        "# 5",
        "\" rain \"",
        "'rain'",
    ];
    let keys = KEYS.into_iter().chain(["preset"]);
    let mut cases = 0;
    for key in keys {
        for value in junk.into_iter().chain([huge.as_str()]) {
            // A long run of nines is a finite number only if it fits an `f32`; 10 000 do not.
            for sep in ["=", " = ", "\t=\t"] {
                for end in ["\n", "\r\n", " # note\r\n", ""] {
                    let text = format!("preset = reeded\n{key}{sep}{value}{end}");
                    assert_eq!(parse_look_config(&text), base, "{text:?}");
                    cases += 1;
                }
            }
        }
    }
    assert_eq!(cases, 5 * 21 * 3 * 4);
}

#[test]
fn keys_are_exact_and_other_lines_are_ignored() {
    for line in [
        "Pattern = rain",
        "PATTERN_SCALE = 90",
        "pattern-depth = 1",
        "patternangle = 9",
        "pattern_scale_px = 90",
        "# pattern = rain",
        "pattern rain",
        "[pattern]",
    ] {
        assert_eq!(parse_look_config(line), LookParams::default(), "{line:?}");
    }
}

#[test]
fn windows_text_and_reordered_keys_give_the_same_look() {
    for preset in GlassPreset::ALL {
        let look = LookParams::from_preset(preset);
        let text = format_look_config(&look);
        let reversed: Vec<&str> = text.lines().rev().collect();
        for variant in [
            text.replace('\n', "\r\n"),
            text.replace(" = ", "="),
            reversed.join("\n"),
            format!("{text}{text}"),
            format!("preset = cobalt\npattern = rain\npreset = liquid\n{text}"),
        ] {
            assert_eq!(parse_look_config(&variant), look, "{preset:?}\n{variant}");
        }
    }
}

/// Whatever numbers a look holds, one trip through text reaches a fixed point, the parsed
/// relief is finite, and the shader values stay bounded.
#[test]
fn any_relief_reaches_a_fixed_point_after_one_trip() {
    let numbers = [
        0.0,
        -0.0,
        -0.000_4,
        0.000_4,
        0.999_9,
        -1.0,
        23.4567,
        1.0e9,
        f32::MAX,
        f32::MIN,
        f32::MIN_POSITIVE,
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
    ];
    let mut cases = 0;
    for pattern in GlassPattern::ALL {
        for scale in numbers {
            for depth in numbers {
                for angle in numbers {
                    let surface = SurfaceRelief::new(pattern, scale, depth, angle);
                    let once = parse_look_config(&format_look_config(&with_surface(surface)));
                    let s = once.surface;
                    assert!(
                        s.scale_px.is_finite() && s.depth.is_finite() && s.angle_deg.is_finite(),
                        "{surface:?} -> {s:?}"
                    );
                    assert!(s.to_gpu().iter().all(|v| v.is_finite()), "{surface:?}");
                    let text = format_look_config(&once);
                    assert_eq!(parse_look_config(&text), once, "{surface:?}\n{text}");
                    assert_eq!(format_look_config(&parse_look_config(&text)), text);
                    cases += 1;
                }
            }
        }
    }
    assert_eq!(cases, 11 * 14 * 14 * 14);
}

#[test]
fn near_miss_preset_names_change_nothing() {
    let base = LookParams::from_preset(GlassPreset::Opal);
    for name in [
        "sea-glass",
        "sea glass",
        "_cobalt",
        "cobalt_",
        "cross__reeded",
        "cross_reed",
        "smooth",
        "fluted,reeded",
    ] {
        let text = format!("preset = opal\npreset = \"{name}\"");
        assert_eq!(parse_look_config(&text), base, "{name}");
    }
}
