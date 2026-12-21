use vitrum::{LensBank, LensSpec, SpringRect};

#[test]
fn spring_rect_set_target_ignores_non_finite_dimensions_and_clamps_negatives() {
    let mut rect = SpringRect::new(10.0, 20.0, 120.0, 44.0, 22.0, 24.0);

    // Non-finite targets must be ignored on every channel, including width/height/radius.
    rect.set_target(
        f32::NAN,
        f32::INFINITY,
        f32::NAN,
        f32::NEG_INFINITY,
        f32::NAN,
    );
    assert_eq!(rect.x.target, 10.0);
    assert_eq!(rect.y.target, 20.0);
    assert_eq!(rect.width.target, 120.0);
    assert_eq!(rect.height.target, 44.0);
    assert_eq!(rect.radius.target, 22.0);

    // Finite negative dimensions still clamp to 0.0.
    rect.set_target(30.0, 40.0, -5.0, -10.0, -2.0);
    assert_eq!(rect.x.target, 30.0);
    assert_eq!(rect.y.target, 40.0);
    assert_eq!(rect.width.target, 0.0);
    assert_eq!(rect.height.target, 0.0);
    assert_eq!(rect.radius.target, 0.0);
}

#[test]
fn lens_bank_retarget_with_non_finite_size_preserves_existing_lens_size() {
    let mut bank = LensBank::new();
    bank.set(0, Some(LensSpec::capsule(10.0, 20.0, 100.0, 40.0)));
    for _ in 0..90 {
        bank.step(1.0 / 60.0);
    }

    let mut bad = LensSpec::capsule(10.0, 20.0, 100.0, 40.0);
    bad.width = f32::NAN;
    bad.height = f32::NEG_INFINITY;
    bad.corner_radius = f32::NAN;
    bank.set(0, Some(bad));
    for _ in 0..90 {
        bank.step(1.0 / 60.0);
    }

    let (gpu, count) = bank.pack_gpu();
    assert_eq!(count, 1, "active lens must not collapse to 0x0 on NaN size");
    assert!((gpu[0].rect[2] - 50.0).abs() < 0.1);
    assert!((gpu[0].rect[3] - 20.0).abs() < 0.1);
}
