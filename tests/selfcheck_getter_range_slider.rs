//! `GlassRangeSlider::min_gap` gives the gap that the control holds its handles to.

use vitrum::KeyCode;
use vitrum::components::{GlassRangeSlider, PointerEvent, UiRect};

/// Pushes the active handle toward the other one with keys and pointer, and checks
/// that both stop exactly `gap` apart.
fn check(mut s: GlassRangeSlider, gap: f32, case: &str) {
    let at_rest = |s: &GlassRangeSlider| {
        let (low, high) = s.range();
        assert_eq!(s.min_gap().to_bits(), gap.to_bits(), "{case}");
        assert!(0.0 <= low && high <= 1.0, "{case}: {low} {high}");
        assert!(high - low >= gap - 1e-5, "{case}: {low} {high}");
    };
    let touching = |s: &GlassRangeSlider| {
        at_rest(s);
        let (low, high) = s.range();
        assert!((high - low - gap).abs() < 1e-5, "{case}: {low} {high}");
    };
    at_rest(&s);

    // The lower handle up against the upper one, then the upper one down on it.
    s.on_key(KeyCode::End);
    touching(&s);
    s.on_key(KeyCode::Home);
    s.on_key(KeyCode::Space);
    s.on_key(KeyCode::Home);
    touching(&s);
    s.on_key(KeyCode::End);
    for key in [
        KeyCode::PageDown,
        KeyCode::Left,
        KeyCode::PageUp,
        KeyCode::Up,
    ] {
        s.on_key(key);
        s.step(0.016);
        at_rest(&s);
    }

    // A pointer drag past the other handle, with non-finite moves and steps.
    let (low, _) = s.range();
    s.on_pointer(PointerEvent::Down {
        x: low * 200.0,
        y: 14.0,
    });
    for x in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        s.on_pointer(PointerEvent::Move { x, y: f32::NAN });
        at_rest(&s);
    }
    s.on_pointer(PointerEvent::Move { x: 1000.0, y: 14.0 });
    touching(&s);
    s.on_pointer(PointerEvent::Up { x: 1000.0, y: 14.0 });
    for dt in [0.016, 10.0, -1.0, f32::NAN, f32::INFINITY] {
        s.step(dt);
        at_rest(&s);
    }
}

#[test]
fn min_gap_is_the_gap_the_handles_keep() {
    // (low, high, gap given, gap used)
    let cases = [
        (0.2, 0.8, 0.1, 0.1),
        (0.8, 0.2, 0.1, 0.1),
        (0.96, 0.99, 0.25, 0.25),
        (0.5, 0.5, 0.3, 0.3),
        (0.0, 1.0, 0.0, 0.0),
        (0.0, 1.0, 0.9, 0.9),
        (0.2, 0.8, 5.0, 0.9),
        (0.2, 0.8, -1.0, 0.0),
        (0.2, 0.8, f32::NAN, 0.05),
        (0.2, 0.8, f32::INFINITY, 0.05),
        (0.2, 0.8, f32::NEG_INFINITY, 0.05),
        (f32::NAN, f32::INFINITY, 0.2, 0.2),
        (f32::NEG_INFINITY, f32::NAN, f32::NAN, 0.05),
        (7.0, -7.0, 0.4, 0.4),
    ];
    for (low, high, given, gap) in cases {
        let s = GlassRangeSlider::new(UiRect::new(0.0, 10.0, 200.0, 8.0), low, high, given);
        check(s, gap, &format!("new({low}, {high}, {given})"));
    }
}
