//! Built-in preset names offered by the registry.

use vitrum::{GlassPreset, LookParams, PresetRegistry};

const BUILTINS: [(&str, GlassPreset); 23] = [
    ("liquid", GlassPreset::Liquid),
    ("frosted", GlassPreset::Frosted),
    ("crystal", GlassPreset::Crystal),
    ("obsidian", GlassPreset::Obsidian),
    ("acrylic", GlassPreset::Acrylic),
    ("light_frost", GlassPreset::LightFrost),
    ("vision_glass", GlassPreset::VisionGlass),
    ("midnight_smoke", GlassPreset::MidnightSmoke),
    ("aurora", GlassPreset::Aurora),
    ("warm_amber", GlassPreset::WarmAmber),
    ("fluted", GlassPreset::Fluted),
    ("reeded", GlassPreset::Reeded),
    ("cross_reeded", GlassPreset::CrossReeded),
    ("prismatic", GlassPreset::Prismatic),
    ("diamond", GlassPreset::Diamond),
    ("hammered", GlassPreset::Hammered),
    ("pebbled", GlassPreset::Pebbled),
    ("seeded", GlassPreset::Seeded),
    ("rain", GlassPreset::Rain),
    ("antique", GlassPreset::Antique),
    ("opal", GlassPreset::Opal),
    ("sea_glass", GlassPreset::SeaGlass),
    ("cobalt", GlassPreset::Cobalt),
];

fn sorted_names() -> Vec<&'static str> {
    let mut names: Vec<_> = BUILTINS.iter().map(|(name, _)| *name).collect();
    names.sort_unstable();
    names
}

#[test]
fn every_glass_preset_is_offered_once_by_name() {
    for preset in GlassPreset::ALL {
        let count = BUILTINS.iter().filter(|(_, p)| *p == preset).count();
        assert_eq!(count, 1, "{preset:?}");
    }
    for reg in [PresetRegistry::with_builtins(), PresetRegistry::default()] {
        assert_eq!(reg.names(), sorted_names());
        for (name, preset) in BUILTINS {
            let expected = Some(LookParams::from_preset(preset));
            let upper = name.to_ascii_uppercase();
            let padded = format!(" \t{upper}\n ");
            for spelling in [name, upper.as_str(), padded.as_str()] {
                assert_eq!(reg.get(spelling), expected, "{spelling:?}");
            }
        }
    }
}

#[test]
fn names_that_were_not_registered_do_not_resolve() {
    let mut reg = PresetRegistry::with_builtins();
    for name in [
        "",
        "   ",
        "crossreeded",
        "seaglass",
        "lightfrost",
        "smooth",
        "sea glass",
    ] {
        assert_eq!(reg.get(name), None, "{name:?}");
    }
    for blank in ["", " \t\n"] {
        reg.register(blank, LookParams::default());
        reg.register_from_config(blank, "frost = 0.5");
    }
    assert_eq!(reg.names(), sorted_names());
}

#[test]
fn a_user_preset_replaces_any_builtin_and_only_that_one() {
    for (name, preset) in BUILTINS {
        let mut custom = LookParams::from_preset(preset);
        custom.grain = 0.123;
        let spelling = format!(" {} ", name.to_ascii_uppercase());

        let mut by_value = PresetRegistry::with_builtins();
        by_value.register(&spelling, custom);
        let mut by_config = PresetRegistry::with_builtins();
        by_config.register_from_config(&spelling, "frost = 0.37");
        let parsed = LookParams {
            frost: 0.37,
            ..LookParams::default()
        };

        for (reg, expected) in [(by_value, custom), (by_config, parsed)] {
            assert_eq!(reg.names(), sorted_names(), "{name}");
            assert_eq!(reg.get(name), Some(expected), "{name}");
            for (other, other_preset) in BUILTINS.iter().filter(|(n, _)| *n != name) {
                let kept = Some(LookParams::from_preset(*other_preset));
                assert_eq!(reg.get(other), kept, "{other} after {name}");
            }
        }
    }
}

#[test]
fn a_new_user_name_is_added_beside_the_builtins() {
    let mut reg = PresetRegistry::with_builtins();
    reg.register("Mine", LookParams::default());
    assert_eq!(reg.names().len(), 24);
    assert_eq!(reg.get("mine"), Some(LookParams::default()));
}

#[test]
fn attack_spellings_resolve_by_case_and_outer_space_only() {
    let reg = PresetRegistry::with_builtins();
    let pads = ["", " ", "  ", "\t", "\r\n", "\n", "\u{a0}", "\u{3000}"];
    let mut hits = 0;
    for (name, preset) in BUILTINS {
        let expected = Some(LookParams::from_preset(preset));
        let alternating: String = name
            .chars()
            .enumerate()
            .map(|(i, c)| {
                if i % 2 == 0 {
                    c.to_ascii_uppercase()
                } else {
                    c
                }
            })
            .collect();
        for before in pads {
            for after in pads {
                let spelling = format!("{before}{alternating}{after}");
                assert_eq!(reg.get(&spelling), expected, "{spelling:?}");
                hits += 1;
            }
        }

        let mut near = vec![
            format!("{name}s"),
            format!("x{name}"),
            format!("_{name}"),
            format!("{name}_"),
            format!("{name}\0"),
            format!("\"{name}\""),
            format!("{name} {name}"),
            format!("\u{feff}{name}"),
            name[..name.len() - 1].to_owned(),
            name[1..].to_owned(),
            format!("{} {}", &name[..1], &name[1..]),
        ];
        if name.contains('_') {
            for joint in ["", "-", " ", "__"] {
                near.push(name.replace('_', joint));
            }
        }
        for wrong in near {
            assert_eq!(reg.get(&wrong), None, "{wrong:?}");
        }
    }
    assert_eq!(hits, 23 * 64);
    let huge = "rain".repeat(100_000);
    for wrong in [
        huge.as_str(),
        "ra\u{131}n",
        "\u{ff52}ain",
        "\u{212a}",
        "ra\u{301}in",
    ] {
        assert_eq!(reg.get(wrong), None);
    }
}

#[test]
fn attack_replacements_stay_in_their_own_registry_and_are_repeatable() {
    let original = PresetRegistry::with_builtins();
    let mut changed = original.clone();
    let custom = LookParams {
        grain: 0.123,
        ..LookParams::default()
    };
    for _ in 0..2 {
        for (name, _) in BUILTINS {
            changed.register(name, custom);
        }
        assert_eq!(changed.names(), sorted_names());
    }
    for (name, preset) in BUILTINS {
        assert_eq!(changed.get(name), Some(custom), "{name}");
        let expected = Some(LookParams::from_preset(preset));
        assert_eq!(original.get(name), expected, "{name}");
        assert_eq!(PresetRegistry::default().get(name), expected, "{name}");
    }
}
