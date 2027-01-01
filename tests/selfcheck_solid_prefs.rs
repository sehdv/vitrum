//! Which colour a pane that must be solid gets.

use vitrum::{
    GlassPreset, LookParams, SystemGlassPrefs, ToneMode, query_window_rgb, solid_backdrop_for_prefs,
};

const WINDOW: [f32; 3] = [0.25, 0.5, 0.75];

fn prefs(high_contrast: bool, transparency_enabled: bool, light: bool) -> SystemGlassPrefs {
    SystemGlassPrefs {
        high_contrast,
        transparency_enabled,
        apps_use_light_theme: light,
        ..Default::default()
    }
}

/// The colour the renderer tints with once `Auto` follows the app theme.
fn look_colour(mut look: LookParams, light: bool) -> [f32; 3] {
    if look.tone == ToneMode::Auto {
        look.tone = if light {
            ToneMode::Light
        } else {
            ToneMode::Dark
        };
    }
    look.resolve(0.5).tint_rgb
}

#[test]
fn every_preset_and_tone_under_every_setting() {
    for preset in GlassPreset::ALL {
        for tone in [ToneMode::Auto, ToneMode::Dark, ToneMode::Light] {
            let mut look = LookParams::from_preset(preset);
            look.tone = tone;
            for light in [false, true] {
                let solid = |hc, transparent| {
                    solid_backdrop_for_prefs(look, prefs(hc, transparent, light), WINDOW)
                };
                let case = format!("{preset:?} {tone:?} light={light}");
                assert_eq!(solid(false, true), None, "{case}");
                assert_eq!(
                    solid(false, false),
                    Some(look_colour(look, light)),
                    "{case}"
                );
                // High contrast wins whatever the transparency setting says.
                assert_eq!(solid(true, true), Some(WINDOW), "{case}");
                assert_eq!(solid(true, false), Some(WINDOW), "{case}");
            }
        }
    }
}

#[test]
fn untinted_looks_follow_the_tone_and_tinted_ones_keep_their_colour() {
    let off = |look, light| {
        solid_backdrop_for_prefs(look, prefs(false, false, light), WINDOW).expect("solid")
    };
    let auto = LookParams::from_preset(GlassPreset::Crystal);
    assert!(off(auto, true)[0] > 0.9 && off(auto, false)[0] < 0.1);

    let mut tinted = auto;
    tinted.tint_color = Some([0.1, 0.6, 0.9]);
    assert_eq!(off(tinted, true), [0.1, 0.6, 0.9]);
    assert_eq!(off(tinted, false), [0.1, 0.6, 0.9]);
}

#[test]
fn hostile_values_stay_finite_and_in_range() {
    let values = [
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
        f32::MAX,
        f32::MIN,
        -1.0,
        -0.0,
        2.0,
    ];
    for a in values {
        for b in values {
            let mut look = LookParams::from_preset(GlassPreset::Liquid);
            look.tint_color = Some([a, b, a]);
            (look.tint, look.frost, look.saturation) = (a, b, a);
            for (hc, transparent) in [(true, true), (true, false), (false, false)] {
                let got = solid_backdrop_for_prefs(look, prefs(hc, transparent, true), [b, a, b])
                    .expect("solid");
                assert!(
                    got.iter().all(|v| (0.0..=1.0).contains(v)),
                    "{a} {b}: {got:?}"
                );
            }
        }
    }
}

#[test]
fn live_window_colour_is_in_range() {
    assert!(query_window_rgb().iter().all(|v| (0.0..=1.0).contains(v)));
}

/// The two base colours, written down here so a wrong tone cannot confirm itself.
const DARK: [f32; 3] = [0.06, 0.07, 0.09];
const LIGHT: [f32; 3] = [0.95, 0.96, 0.98];

/// What a colour channel becomes: kept in range, and mid grey when it is not a number.
fn bounded(v: f32) -> f32 {
    if v.is_finite() {
        v.clamp(0.0, 1.0)
    } else {
        0.5
    }
}

#[test]
fn every_setting_and_input_matches_the_written_rule() {
    let tints = [
        None,
        Some([0.0, 0.0, 0.0]),
        Some([1.0, 1.0, 1.0]),
        Some([0.2, 0.4, 0.8]),
        Some([f32::NAN, 1.5, -0.5]),
        Some([f32::MIN_POSITIVE, f32::INFINITY, 0.999_999]),
    ];
    let windows = [
        [0.0, 0.0, 0.0],
        [1.0, 1.0, 1.0],
        [0.9, 0.1, 0.3],
        [-1.0, f32::NAN, 7.0],
    ];
    let tones = [ToneMode::Auto, ToneMode::Dark, ToneMode::Light];
    let strengths = [0.0, 0.5, 1.0, f32::NAN];
    let mut cases = 0;
    for bits in 0..32_u8 {
        let on = |bit: u8| bits & (1 << bit) != 0;
        let p = SystemGlassPrefs {
            high_contrast: on(0),
            transparency_enabled: on(1),
            apps_use_light_theme: on(2),
            animations_enabled: on(3),
            accent_rgb: on(4).then_some([0.0, 0.47, 0.84]),
        };
        for (tint_color, tone, strength) in tints.into_iter().flat_map(|c| {
            tones
                .into_iter()
                .flat_map(move |t| strengths.map(move |s| (c, t, s)))
        }) {
            let mut look = LookParams::from_preset(GlassPreset::Liquid);
            (look.tint_color, look.tone, look.tint) = (tint_color, tone, strength);
            let light = tone == ToneMode::Light || (tone == ToneMode::Auto && on(2));
            for window in windows {
                let want = if on(0) {
                    Some(window.map(bounded))
                } else if on(1) {
                    None
                } else {
                    Some(tint_color.map_or(if light { LIGHT } else { DARK }, |c| c.map(bounded)))
                };
                let got = solid_backdrop_for_prefs(look, p, window);
                assert_eq!(got, want, "{p:?} {tint_color:?} {tone:?} {window:?}");
                cases += 1;
            }
        }
    }
    assert_eq!(cases, 32 * 6 * 3 * 4 * 4);
}

#[test]
fn live_window_colour_is_what_windows_reports() {
    use windows::Win32::Graphics::Gdi::{COLOR_WINDOW, GetSysColor};
    // SAFETY: `GetSysColor` takes an index by value and has no preconditions.
    let colorref = unsafe { GetSysColor(COLOR_WINDOW) };
    let want = [0, 8, 16].map(|shift| f32::from((colorref >> shift) as u8) / 255.0);
    assert_eq!(query_window_rgb(), want);
}
