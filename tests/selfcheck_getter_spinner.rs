//! The spinner tells whether it was asked to spin, as a screen reader needs it.

use vitrum::components::{GlassSpinner, UiRect};

const NAN: f32 = f32::NAN;
const INF: f32 = f32::INFINITY;
const MAX: f32 = f32::MAX;

/// Steps with ordinary and hostile times, none of which may change the answer.
fn assert_holds(s: &mut GlassSpinner, want: bool, case: &str) {
    assert_eq!(s.is_active(), want, "{case}, before any step");
    for dt in [1.0 / 60.0, NAN, -1.0, 0.0, INF, MAX, 10.0] {
        s.step(dt);
        assert_eq!(s.is_active(), want, "{case}, after step({dt})");
    }
}

#[test]
fn is_active_is_what_set_active_last_asked_for() {
    let sizes = [
        (40.0, 40.0),
        (0.0, 0.0),
        (-8.0, -8.0),
        (NAN, 40.0),
        (INF, INF),
        (MAX, MAX),
    ];
    // Calls in order; none at all is a new spinner.
    let cases: [&[bool]; 6] = [
        &[],
        &[true],
        &[false],
        &[true, true],
        &[true, false],
        &[true, false, true],
    ];
    for (width, height) in sizes {
        for calls in cases {
            let bounds = UiRect {
                x: 0.0,
                y: 0.0,
                width,
                height,
            };
            let want = calls.last().copied().unwrap_or(false);
            let case = format!("{width}x{height} {calls:?}");

            // All at once, with no step between the calls.
            let mut s = GlassSpinner::new(bounds);
            for &active in calls {
                s.set_active(active);
            }
            assert_holds(&mut s, want, &case);

            // With the fade under way or settled between the calls.
            let mut s = GlassSpinner::new(bounds);
            for &active in calls {
                s.set_active(active);
                assert_holds(&mut s, active, &case);
            }
        }
    }
}

#[test]
fn a_spinner_still_fading_out_is_not_active() {
    let mut s = GlassSpinner::new(UiRect::new(0.0, 0.0, 40.0, 40.0));
    s.set_active(true);
    for _ in 0..60 {
        s.step(1.0 / 60.0);
    }
    s.set_active(false);
    assert!(s.step(1.0 / 60.0) && s.opacity() > 0.0);
    assert!(!s.is_active());
}
