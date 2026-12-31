//! Cobalt and sea glass are strongly coloured, and diamond keeps its pattern.

use vitrum::GlassPreset::{self, Cobalt, Diamond, SeaGlass};
use vitrum::{
    AdaptivePalette, BackdropReading, GlassPattern, LookParams, SurfaceRelief, SystemGlassPrefs,
    ToneMode, adaptive_palette, effective_look_for_prefs,
};

/// The backdrop as it shows through the tint.
fn mixed(look: LookParams, grey: f32) -> [f32; 3] {
    let r = look.resolve(grey);
    r.tint_rgb
        .map(|t| grey * (1.0 - r.tint_alpha) + t * r.tint_alpha)
}

type Hue = fn([f32; 3]) -> f32;
const BLUE: Hue = |[r, _, b]| b - r;
const GREEN: Hue = |[r, g, b]| g - (r + b) / 2.0;

/// preset, its tint and tint colour before they were strengthened, the hue it leans to
const STRENGTHENED: [(GlassPreset, f32, [f32; 3], Hue); 2] = [
    (Cobalt, 0.42, [0.04, 0.14, 0.56], BLUE),
    (SeaGlass, 0.36, [0.42, 0.72, 0.66], GREEN),
];

fn before(preset: GlassPreset, tint: f32, colour: [f32; 3]) -> LookParams {
    let mut look = LookParams::from_preset(preset);
    look.tint = tint;
    look.tint_color = Some(colour);
    look
}

#[test]
fn the_tint_colours_every_grey_more_than_before() {
    for (preset, tint, colour, hue) in STRENGTHENED {
        let new = LookParams::from_preset(preset);
        let old = before(preset, tint, colour);
        // Mid-grey and white are in the grid, at 10 and 20 twentieths.
        for step in 1..=20 {
            let grey = step as f32 / 20.0;
            let (was, is) = (hue(mixed(old, grey)), hue(mixed(new, grey)));
            assert!(was > 0.0 && is > was, "{preset:?} on {grey}: {was} -> {is}");
        }
        assert!(
            mixed(new, 0.0).iter().all(|v| (0.0..=1.0).contains(v)),
            "{preset:?}"
        );
    }
}

#[test]
fn diamond_keeps_a_visible_pattern() {
    let surface = LookParams::from_preset(Diamond).surface;
    assert_eq!(surface.pattern, GlassPattern::Diamond);
    let [_, scale, depth, angle] = surface.to_gpu();
    assert_eq!((scale, angle), (32.0, 0.0));
    assert!(depth > 0.2 && depth < 0.60, "{depth}");
}

#[test]
fn text_over_cobalt_keeps_its_tone() {
    let new = LookParams::from_preset(Cobalt);
    let old = before(Cobalt, 0.42, [0.04, 0.14, 0.56]);
    assert_eq!(new.tone, ToneMode::Dark);
    for luma in [0.0, 0.5, 1.0, -3.0, f32::NAN, f32::INFINITY] {
        assert_eq!(new.resolve(luma).light_weight, 0.0, "{luma}");
    }
    // Light ink up to mid-grey, dark ink on white.
    for (grey, dark_ink) in [(0.0, false), (0.25, false), (0.5, false), (1.0, true)] {
        for look in [old, new] {
            let reading = BackdropReading {
                luma: grey,
                dominant_rgb: [grey; 3],
                prefers_light_ui: dark_ink,
            };
            let palette = adaptive_palette(reading, look.resolve(grey));
            assert_eq!(palette.is_light_surface, dark_ink, "{grey} {look:?}");
        }
    }
}

#[test]
fn the_strengthened_numbers_are_exactly_these() {
    assert_eq!(
        LookParams::from_preset(Diamond).surface,
        SurfaceRelief::new(GlassPattern::Diamond, 32.0, 0.40, 0.0)
    );
    let sea = LookParams::from_preset(SeaGlass);
    assert_eq!((sea.tint, sea.tint_color), (0.50, Some([0.42, 0.72, 0.66])));
    let cobalt = LookParams::from_preset(Cobalt);
    assert_eq!(
        (cobalt.tint, cobalt.tint_color),
        (0.58, Some([0.02, 0.10, 0.52]))
    );
}

/// What the shader does to a grey pixel at `edge_t` of the bevel: absorb, saturate, tint.
fn shaded(look: LookParams, grey: f32, edge_t: f32) -> [f32; 3] {
    let r = look.resolve(grey);
    let absorbed = r
        .tint_rgb
        .map(|t| grey * (-(1.0 - t).max(0.05) * edge_t * r.tint_alpha * 0.85).exp());
    let [red, green, blue] = absorbed;
    let luma = 0.2126 * red + 0.7152 * green + 0.0722 * blue;
    [0, 1, 2].map(|c| {
        let saturated = (luma + (absorbed[c] - luma) * r.saturation).clamp(0.0, 1.0);
        saturated * (1.0 - r.tint_alpha) + r.tint_rgb[c] * r.tint_alpha
    })
}

#[test]
fn the_hue_is_stronger_across_the_pane_and_its_rim() {
    let mut cases = 0;
    for (preset, tint, colour, hue) in STRENGTHENED {
        let new = LookParams::from_preset(preset);
        let old = before(preset, tint, colour);
        for grey_step in 0..=200 {
            let grey = grey_step as f32 / 200.0;
            for edge_step in 0..=20 {
                let edge_t = edge_step as f32 / 20.0;
                let is = shaded(new, grey, edge_t);
                assert!(is.iter().all(|v| (0.0..=1.0).contains(v)));
                // Black has no colour of its own to compare against.
                if grey_step > 0 {
                    let (was, is) = (hue(shaded(old, grey, edge_t)), hue(is));
                    assert!(is > was, "{preset:?} {grey} {edge_t}: {was} -> {is}");
                }
                cases += 1;
            }
        }
    }
    assert_eq!(cases, 2 * 201 * 21);
}

/// Every dominant colour and luminance in steps of a tenth.
fn backdrops() -> impl Iterator<Item = BackdropReading> {
    (0..11 * 11 * 11 * 11).map(|i| {
        let tenth = |place: u32| (i / 11_u32.pow(place) % 11) as f32 / 10.0;
        BackdropReading {
            luma: tenth(3),
            dominant_rgb: [tenth(0), tenth(1), tenth(2)],
            prefers_light_ui: false,
        }
    })
}

fn palette(look: LookParams, reading: BackdropReading) -> AdaptivePalette {
    adaptive_palette(reading, look.resolve(reading.luma))
}

#[test]
fn text_over_cobalt_stays_readable_on_every_colour() {
    let new = LookParams::from_preset(Cobalt);
    let old = before(Cobalt, 0.42, [0.04, 0.14, 0.56]);
    let prefs = SystemGlassPrefs {
        apps_use_light_theme: false,
        transparency_enabled: true,
        high_contrast: true,
        animations_enabled: true,
        accent_rgb: None,
    };
    let (flat_new, flat_old) = (
        effective_look_for_prefs(new, prefs),
        effective_look_for_prefs(old, prefs),
    );
    let mut cases = 0;
    for reading in backdrops() {
        let (was, is) = (palette(old, reading), palette(new, reading));
        // The two inks cross over just above 4.0.
        assert!(is.contrast_ratio >= 4.0, "{reading:?}");
        // Light ink stays light ink: the darker glass never turns it dark.
        assert!(was.is_light_surface || !is.is_light_surface, "{reading:?}");
        // In high contrast the tint covers most of the backdrop.
        let (was, is) = (palette(flat_old, reading), palette(flat_new, reading));
        assert!(!is.is_light_surface, "{reading:?}");
        // Where the ink was light already, a darker tint only helps it.
        assert!(
            was.is_light_surface || is.contrast_ratio >= was.contrast_ratio,
            "{reading:?}"
        );
        assert!(is.contrast_ratio >= 4.0, "{reading:?}");
        cases += 1;
    }
    assert_eq!(cases, 14641);
}
