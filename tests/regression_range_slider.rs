use vitrum::components::{GlassRangeSlider, PointerEvent, UiRect};

#[test]
fn range_slider_new_enforces_min_gap_near_upper_bound() {
    let track = UiRect::new(0.0, 10.0, 200.0, 8.0);

    let s1 = GlassRangeSlider::new(track, 0.95, 0.98, 0.2);
    let (lo1, hi1) = s1.range();
    assert!(
        hi1 - lo1 >= 0.2 - 1e-5,
        "expected gap >= 0.2, got ({lo1}, {hi1})"
    );
    assert!((0.0..=1.0).contains(&lo1) && (0.0..=1.0).contains(&hi1));

    let s2 = GlassRangeSlider::new(track, 1.0, 1.0, 0.1);
    let (lo2, hi2) = s2.range();
    assert!(
        hi2 - lo2 >= 0.1 - 1e-5,
        "expected gap >= 0.1, got ({lo2}, {hi2})"
    );
    assert!((hi2 - 1.0).abs() < 1e-5);
}

#[test]
fn range_slider_ignores_non_finite_pointer_move_during_drag() {
    let mut s = GlassRangeSlider::new(UiRect::new(0.0, 10.0, 200.0, 8.0), 0.2, 0.8, 0.1);
    // Start dragging high thumb at x=160 (t=0.8)
    s.on_pointer(PointerEvent::Down { x: 160.0, y: 14.0 });
    assert_eq!(s.range(), (0.2, 0.8));

    // Non-finite Move coordinates must be ignored rather than snapping the thumb to 0.0.
    assert_eq!(
        s.on_pointer(PointerEvent::Move {
            x: f32::NAN,
            y: 14.0
        }),
        None
    );
    assert_eq!(
        s.on_pointer(PointerEvent::Move {
            x: f32::INFINITY,
            y: 14.0
        }),
        None
    );
    assert_eq!(s.range(), (0.2, 0.8));
}
