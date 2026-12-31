//! Surface relief carried by looks and presets.

use vitrum::GlassPattern as P;
use vitrum::GlassPreset::{self, *};
use vitrum::ToneMode::{self, Auto, Dark, Light};
use vitrum::{LookParams, SurfaceRelief, SystemGlassPrefs, effective_look_for_prefs};

/// frost, tint, refraction, dispersion, saturation, rim_light, grain
type Scalars = [f32; 7];
/// `None` is flat glass, otherwise pattern, scale, depth, angle.
type Relief = Option<(P, f32, f32, f32)>;
type Row = (GlassPreset, Scalars, Option<[f32; 3]>, ToneMode, Relief);

#[rustfmt::skip]
const TABLE: [Row; 23] = [
    (Liquid, [0.14, 0.22, 0.72, 0.42, 1.28, 0.65, 0.0], None, Dark, None),
    (Frosted, [0.72, 0.32, 0.38, 0.18, 1.18, 0.48, 0.04], None, Dark, None),
    (Crystal, [0.04, 0.08, 0.85, 0.55, 1.15, 0.78, 0.0], None, Auto, None),
    (Obsidian, [0.55, 0.62, 0.30, 0.12, 1.08, 0.36, 0.03], Some([0.04, 0.05, 0.07]), Dark, None),
    (Acrylic, [0.82, 0.44, 0.12, 0.04, 1.12, 0.28, 0.05], None, Dark, None),
    (LightFrost, [0.68, 0.34, 0.42, 0.22, 1.20, 0.55, 0.03], None, Light, None),
    (VisionGlass, [0.26, 0.24, 0.78, 0.48, 1.24, 0.74, 0.01], None, Auto, None),
    (MidnightSmoke, [0.48, 0.72, 0.28, 0.14, 1.06, 0.34, 0.03], Some([0.03, 0.04, 0.06]), Dark, None),
    (Aurora, [0.34, 0.28, 0.68, 0.58, 1.32, 0.66, 0.02], Some([0.07, 0.22, 0.26]), Dark, None),
    (WarmAmber, [0.62, 0.34, 0.36, 0.20, 1.14, 0.46, 0.04], Some([0.22, 0.14, 0.07]), Dark, None),
    (Fluted, [0.18, 0.16, 0.60, 0.20, 1.10, 0.60, 0.02], None, Auto, Some((P::Fluted, 28.0, 0.70, 0.0))),
    (Reeded, [0.10, 0.14, 0.55, 0.24, 1.10, 0.65, 0.02], None, Auto, Some((P::Reeded, 14.0, 0.65, 0.0))),
    (CrossReeded, [0.16, 0.16, 0.50, 0.18, 1.05, 0.60, 0.02], None, Auto, Some((P::CrossReeded, 18.0, 0.60, 0.0))),
    (Prismatic, [0.04, 0.10, 0.70, 0.60, 1.20, 0.80, 0.0], None, Auto, Some((P::Prismatic, 24.0, 0.60, 0.0))),
    (Diamond, [0.06, 0.12, 0.62, 0.36, 1.12, 0.72, 0.01], None, Auto, Some((P::Diamond, 32.0, 0.40, 0.0))),
    (Hammered, [0.14, 0.18, 0.55, 0.20, 1.08, 0.62, 0.02], None, Auto, Some((P::Hammered, 36.0, 0.60, 0.0))),
    (Pebbled, [0.28, 0.22, 0.45, 0.14, 1.05, 0.52, 0.03], None, Auto, Some((P::Pebbled, 14.0, 0.55, 0.0))),
    (Seeded, [0.04, 0.10, 0.60, 0.22, 1.06, 0.62, 0.01], None, Auto, Some((P::Seeded, 48.0, 0.70, 0.0))),
    (Rain, [0.12, 0.16, 0.55, 0.20, 1.08, 0.60, 0.02], None, Auto, Some((P::Rain, 26.0, 0.65, 0.0))),
    (Antique, [0.03, 0.10, 0.50, 0.16, 1.04, 0.50, 0.01], Some([0.90, 0.95, 0.88]), Auto, Some((P::Antique, 140.0, 0.45, 0.0))),
    (Opal, [0.90, 0.46, 0.20, 0.06, 0.90, 0.48, 0.03], Some([0.96, 0.95, 0.97]), Light, None),
    (SeaGlass, [0.66, 0.50, 0.34, 0.12, 1.05, 0.44, 0.05], Some([0.42, 0.72, 0.66]), Auto, None),
    (Cobalt, [0.10, 0.58, 0.66, 0.34, 1.30, 0.66, 0.01], Some([0.02, 0.10, 0.52]), Dark, None),
];

const LUMAS: [f32; 6] = [0.0, 0.5, 1.0, -3.0, f32::NAN, f32::INFINITY];

fn expected(row: &Row) -> LookParams {
    let &(
        _,
        [
            frost,
            tint,
            refraction,
            dispersion,
            saturation,
            rim_light,
            grain,
        ],
        tint_color,
        tone,
        relief,
    ) = row;
    let mut look = LookParams::from_preset(Liquid);
    look.frost = frost;
    look.tint = tint;
    look.refraction = refraction;
    look.dispersion = dispersion;
    look.saturation = saturation;
    look.rim_light = rim_light;
    look.grain = grain;
    look.tint_color = tint_color;
    look.tone = tone;
    look.surface = relief.map_or(SurfaceRelief::SMOOTH, |(p, s, d, a)| {
        SurfaceRelief::new(p, s, d, a)
    });
    look
}

fn prefs(transparency_enabled: bool, high_contrast: bool) -> SystemGlassPrefs {
    SystemGlassPrefs {
        apps_use_light_theme: false,
        transparency_enabled,
        high_contrast,
        animations_enabled: true,
        accent_rgb: None,
    }
}

#[test]
fn every_preset_has_its_listed_values() {
    for row in &TABLE {
        assert_eq!(LookParams::from_preset(row.0), expected(row), "{:?}", row.0);
    }
    assert_eq!(LookParams::default(), LookParams::from_preset(Liquid));
}

#[test]
fn all_lists_every_preset_in_declaration_order() {
    assert_eq!(GlassPreset::ALL, TABLE.map(|row| row.0));
    for (index, preset) in GlassPreset::ALL.into_iter().enumerate() {
        assert_eq!(preset as usize, index, "{preset:?}");
    }
}

#[test]
fn patterned_presets_cover_every_pattern_once() {
    let patterns: Vec<P> = GlassPreset::ALL
        .into_iter()
        .map(|preset| LookParams::from_preset(preset).surface)
        .filter(|surface| surface.pattern != P::Smooth)
        .inspect(|surface| assert!(surface.depth > 0.0))
        .map(|surface| surface.pattern)
        .collect();
    assert_eq!(patterns, P::ALL[1..]);
}

#[test]
fn every_preset_resolves_finite_and_in_range() {
    for preset in GlassPreset::ALL {
        let look = LookParams::from_preset(preset);
        for luma in LUMAS {
            let r = look.resolve(luma);
            let unit = [
                r.frost,
                r.tint_alpha,
                r.refraction,
                r.dispersion,
                r.rim_light,
                r.grain,
                r.light_weight,
            ];
            for v in unit.into_iter().chain(r.tint_rgb) {
                assert!((0.0..=1.0).contains(&v), "{preset:?} {luma} {v}");
            }
            assert!((0.0..=2.0).contains(&r.saturation));
            assert!((0.5..=2.5).contains(&r.blur_offset));
            assert!(r.blur_passes <= 5);
            let surface = look.surface.to_gpu();
            assert!(surface.iter().all(|v| v.is_finite()), "{preset:?}");
        }
    }
}

#[test]
fn hostile_relief_is_bounded() {
    let values = [
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
        f32::MAX,
        -f32::MAX,
        -1.0,
        -0.0,
        0.5,
        1e9,
    ];
    for pattern in P::ALL {
        for a in values {
            for b in values {
                for (scale, depth, angle) in [(a, b, a), (b, a, b), (a, a, b)] {
                    let mut look = LookParams::from_preset(Fluted);
                    look.surface = SurfaceRelief::new(pattern, scale, depth, angle);
                    let [id, s, d, r] = look.surface.to_gpu();
                    assert!((0.0..=10.0).contains(&id));
                    assert!((4.0..=400.0).contains(&s));
                    assert!((0.0..=1.0).contains(&d));
                    assert!((0.0..std::f32::consts::TAU).contains(&r));
                }
            }
        }
    }
}

#[test]
fn accessibility_flattens_every_surface() {
    let mut hand_set = LookParams::from_preset(Liquid);
    hand_set.surface = SurfaceRelief::new(P::Rain, f32::NAN, 9.0, 33.0);
    let looks = GlassPreset::ALL
        .into_iter()
        .map(LookParams::from_preset)
        .chain([hand_set]);
    for look in looks {
        for (transparency, high_contrast) in [(true, true), (false, false), (false, true)] {
            let adapted = effective_look_for_prefs(look, prefs(transparency, high_contrast));
            assert_eq!(adapted.surface, SurfaceRelief::SMOOTH, "{look:?}");
            assert_eq!(adapted.surface.to_gpu(), SurfaceRelief::SMOOTH.to_gpu());
        }
        let normal = effective_look_for_prefs(look, prefs(true, false));
        // Compared through `to_gpu` so that a NaN field does not fail equality.
        assert_eq!(normal.surface.pattern, look.surface.pattern);
        assert_eq!(normal.surface.to_gpu(), look.surface.to_gpu());
    }
}

#[test]
fn every_prefs_combination_flattens_only_for_accessibility() {
    let flags = [false, true];
    let tones = [Dark, Light, Auto];
    let mut cases = 0;
    for preset in GlassPreset::ALL {
        for tone in tones {
            let mut look = LookParams::from_preset(preset);
            look.tone = tone;
            for apps_light in flags {
                for transparency in flags {
                    for high_contrast in flags {
                        for animations_enabled in flags {
                            let p = SystemGlassPrefs {
                                apps_use_light_theme: apps_light,
                                transparency_enabled: transparency,
                                high_contrast,
                                animations_enabled,
                                accent_rgb: Some([0.2, 0.4, 0.8]),
                            };
                            let resolved_tone = match tone {
                                Auto if apps_light => Light,
                                Auto => Dark,
                                other => other,
                            };
                            let mut want = look;
                            want.tone = resolved_tone;
                            if high_contrast || !transparency {
                                want.frost = 0.0;
                                want.tint = look.tint.clamp(0.88, 1.0);
                                want.refraction = 0.0;
                                want.dispersion = 0.0;
                                want.saturation = 1.0;
                                want.rim_light = 0.0;
                                want.grain = 0.0;
                                want.surface = SurfaceRelief::SMOOTH;
                            }
                            let got = effective_look_for_prefs(look, p);
                            assert_eq!(got, want, "{preset:?} {tone:?} {p:?}");
                            cases += 1;
                        }
                    }
                }
            }
        }
    }
    assert_eq!(cases, 23 * 3 * 16);
}
