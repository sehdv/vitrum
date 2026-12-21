use vitrum::components::{GlassBadge, GlassTooltip, UiRect};
use vitrum::{
    BackdropReading, GlassPreset, LookParams, RecoveryBackoff, adaptive_palette, apply_vibrancy,
    dpi_to_scale, format_look_config, parse_look_config,
};

#[test]
fn m6_public_api_round_trip_vibrancy_config_contrast_and_widgets() {
    let reading = BackdropReading {
        luma: 0.2,
        dominant_rgb: [0.15, 0.35, 0.85],
        prefers_light_ui: false,
    };
    let vibrant = apply_vibrancy(LookParams::from_preset(GlassPreset::Frosted), reading, 0.8);
    let serialized = format_look_config(&vibrant);
    let restored = parse_look_config(&serialized);
    let resolved = restored.resolve(reading.luma);

    let palette = adaptive_palette(reading, resolved);
    assert!(!palette.is_light_surface);
    assert!(palette.contrast_ratio > 6.0);
    assert!((dpi_to_scale(144) - 1.5).abs() < 1e-4);

    let mut backoff = RecoveryBackoff::default();
    assert!(backoff.next_delay().is_some());
    backoff.reset();
    assert_eq!(backoff.attempts(), 0);

    let mut tip = GlassTooltip::default();
    tip.show_for_anchor(
        UiRect::new(20.0, 20.0, 40.0, 24.0),
        100.0,
        28.0,
        UiRect::new(0.0, 0.0, 400.0, 300.0),
        6.0,
    );
    let mut badge = GlassBadge::new(80.0, 10.0, 18.0);
    badge.set_count(5);
    for _ in 0..60 {
        tip.step(1.0 / 60.0);
        badge.step(1.0 / 60.0);
    }
    assert!(tip.lens_spec().is_some());
    assert!(badge.lens_spec().is_some());
}
