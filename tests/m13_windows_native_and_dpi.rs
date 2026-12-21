use vitrum::components::UiRect;
use vitrum::{
    CapturePoolRegistry, GlassPreset, Hwnd, LensSpec, LookParams, SDR_WHITE_NITS, ScreenRect,
    SystemGlassPrefs, WindowCornerPref, aces_tonemap_rgb, dpi_to_scale, effective_look_for_prefs,
    query_monitor_hdr_info, reinhard_tonemap_rgb, scale_lens, scale_rect, set_immersive_dark_mode,
    set_window_border_none, set_window_corner_preference, visible_frame_inset,
};

#[test]
fn m13_high_dpi_scales_geometry_and_lenses_cleanly() {
    let base_rect = UiRect::new(-1920.0, 120.0, 800.0, 600.0);
    let lens = LensSpec::capsule(40.0, 80.0, 220.0, 96.0);

    for dpi in [96u32, 120, 144, 192] {
        let scale = dpi_to_scale(dpi);
        let scaled_r = scale_rect(base_rect, scale);
        assert!((scaled_r.width - base_rect.width * scale).abs() < 1e-3);
        assert!((scaled_r.height - base_rect.height * scale).abs() < 1e-3);

        let scaled_l = scale_lens(lens, scale);
        assert!((scaled_l.width - lens.width * scale).abs() < 1e-3);
        assert!((scaled_l.height - lens.height * scale).abs() < 1e-3);
        assert!((scaled_l.corner_radius - lens.corner_radius * scale).abs() < 1e-3);
    }

    let neg_inset = visible_frame_inset(
        ScreenRect {
            left: -1928,
            top: -8,
            right: -632,
            bottom: 728,
        },
        ScreenRect {
            left: -1920,
            top: 0,
            right: -640,
            bottom: 720,
        },
    );
    assert_eq!(neg_inset, [8.0, 8.0, 8.0, 8.0]);
}

#[test]
fn m13_hdr_and_system_prefs_accessibility_integration() {
    let hdr_default = query_monitor_hdr_info(Hwnd(0));
    assert!(!hdr_default.is_hdr);
    assert_eq!(hdr_default.max_luminance_nits, SDR_WHITE_NITS);

    let aces = aces_tonemap_rgb([6.0, 2.0, 0.5], 1200.0);
    let reinhard = reinhard_tonemap_rgb([6.0, 2.0, 0.5]);
    assert!(
        aces.iter()
            .all(|c| c.is_finite() && (0.0..=1.0).contains(c))
    );
    assert!(
        reinhard
            .iter()
            .all(|c| c.is_finite() && (0.0..=1.0).contains(c))
    );

    let base = LookParams::from_preset(GlassPreset::VisionGlass);
    let prefs = SystemGlassPrefs {
        apps_use_light_theme: true,
        transparency_enabled: false,
        high_contrast: false,
        animations_enabled: true,
        accent_rgb: Some([0.1, 0.5, 0.9]),
    };
    let reduced = effective_look_for_prefs(base, prefs);
    assert_eq!(reduced.frost, 0.0);
    assert_eq!(reduced.refraction, 0.0);
    assert!(reduced.tint >= 0.88);
}

#[test]
fn m13_capture_pool_and_dwm_chrome_safety() {
    let mut pool = CapturePoolRegistry::new();
    let h1 = Hwnd(0x2001);
    let h2 = Hwnd(0x2002);
    assert!(pool.register_window(100, h1));
    assert!(!pool.register_window(100, h2));
    assert_eq!(pool.excluded_hwnds(100).len(), 2);
    assert!(!pool.unregister_window(100, h1));
    assert!(pool.unregister_window(100, h2));
    assert_eq!(pool.active_session_count(), 0);

    let bad = Hwnd(0);
    assert!(set_window_corner_preference(bad, WindowCornerPref::RoundSmall).is_err());
    assert!(set_immersive_dark_mode(bad, false).is_err());
    assert!(set_window_border_none(bad).is_err());
}
