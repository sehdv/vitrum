//! Integration tests for Milestone 11: visible DWM frame bounds, quality tiers,
//! dirty-rect sanitization, precompiled shader lookups, and renderer options.

use vitrum::{
    GlassOptions, GlassPreset, LookParams, QualityTier, ScreenRect, clamp_surface_size,
    sanitize_dirty_rect, scaled_blur_dimensions, visible_frame_inset,
};

#[test]
fn m11_frame_alignment_quality_tiers_and_dirty_rects_work_together() {
    let win_rc = ScreenRect {
        left: 200,
        top: 100,
        right: 1294,
        bottom: 827,
    };
    let ext_rc = ScreenRect {
        left: 207,
        top: 100,
        right: 1287,
        bottom: 820,
    };
    assert_eq!(visible_frame_inset(win_rc, ext_rc), [7.0, 0.0, 7.0, 7.0]);

    assert_eq!(
        scaled_blur_dimensions(1920, 1080, QualityTier::Performance),
        (960, 540)
    );
    assert_eq!(
        scaled_blur_dimensions(1920, 1080, QualityTier::Balanced),
        (1440, 810)
    );
    assert_eq!(
        scaled_blur_dimensions(1920, 1080, QualityTier::Ultra),
        (1920, 1080)
    );

    let opts = GlassOptions {
        look: LookParams::from_preset(GlassPreset::Frosted),
        quality: QualityTier::Performance,
        ..Default::default()
    };
    assert_eq!(opts.quality.max_blur_passes(), 2);

    assert_eq!(clamp_surface_size(0, 20_000), (1, 16_384));
    assert!(
        sanitize_dirty_rect(
            ScreenRect {
                left: 10,
                top: 20,
                right: 110,
                bottom: 120,
            },
            1080,
            720,
        )
        .is_some()
    );
}
