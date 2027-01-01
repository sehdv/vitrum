//! `GlassFloatingToolbar::count` gives the tool count the control itself uses.

use vitrum::components::{GlassFloatingToolbar, UiRect};

const WIDTH: f32 = 240.0;

/// The count is the expected one, and selection and pill width agree with it.
fn check(tb: &GlassFloatingToolbar, count: usize) {
    assert_eq!(tb.count(), count);
    assert!(tb.active() < tb.count());
    // A lens is never narrower than 1 px.
    let slot = (WIDTH / count as f32).max(1.0);
    assert!((tb.lens_spec().width - slot).abs() < 1e-3);
    let mut probe = tb.clone();
    probe.select(count - 1);
    assert_eq!(probe.active(), count - 1);
    for past in [count, count.saturating_add(1), usize::MAX] {
        probe.select(past);
        assert_eq!(probe.active(), count - 1);
    }
}

#[test]
fn count_holds_over_new_select_and_step() {
    // (tools asked, active asked, count expected)
    let table = [
        (0, 0, 1),
        (0, usize::MAX, 1),
        (1, 0, 1),
        (1, 7, 1),
        (4, 2, 4),
        (4, 4, 4),
        (4, usize::MAX, 4),
        (usize::MAX, 0, usize::MAX),
    ];
    for (asked, active, count) in table {
        let mut tb = GlassFloatingToolbar::new(UiRect::new(0.0, 0.0, WIDTH, 34.0), asked, active);
        check(&tb, count);
        for index in [0, 1, count - 1, count, usize::MAX] {
            tb.select(index);
            for dt in [0.016, 0.0, -1.0, f32::NAN, f32::INFINITY, 10.0] {
                tb.step(dt);
                assert_eq!(tb.count(), count);
            }
        }
    }
}
