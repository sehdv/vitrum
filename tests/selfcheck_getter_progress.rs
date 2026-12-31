//! `GlassProgress::mode` gives the mode the control draws.

use vitrum::components::{GlassProgress, ProgressMode, UiRect};

const WIDTH: f32 = 200.0;

/// Input value and the progress the control must take from it (`None`: not finite).
const VALUES: [(f32, Option<f32>); 13] = [
    (-1.0, Some(0.0)),
    (-0.0, Some(0.0)),
    (0.0, Some(0.0)),
    (0.005, Some(0.005)),
    (0.02, Some(0.02)),
    (0.4, Some(0.4)),
    (1.0, Some(1.0)),
    (2.0, Some(1.0)),
    (f32::MIN, Some(0.0)),
    (f32::MAX, Some(1.0)),
    (f32::NAN, None),
    (f32::INFINITY, None),
    (f32::NEG_INFINITY, None),
];

const STEPS: [f32; 6] = [0.0, -1.0, f32::NAN, f32::INFINITY, 1.0 / 60.0, 10.0];

fn bar(initial: f32) -> GlassProgress {
    GlassProgress::new(UiRect::new(0.0, 0.0, WIDTH, 12.0), initial)
}

/// Lets the bar come to rest and checks that it draws what `mode` says.
fn assert_draws_mode(bar: &mut GlassProgress) {
    let mode = bar.mode();
    for _ in 0..600 {
        bar.step(1.0 / 60.0);
    }
    assert_eq!(bar.mode(), mode, "stepping changed the mode");
    match mode {
        ProgressMode::Determinate(p) if WIDTH * p < 2.0 => assert!(bar.fill_lens().is_none()),
        ProgressMode::Determinate(p) => {
            let width = bar.fill_lens().expect("fill lens").width;
            assert!((width - WIDTH * p).abs() < 1.0, "{width} for {p}");
        }
        ProgressMode::Indeterminate => assert!(bar.fill_lens().is_some()),
    }
}

#[test]
fn new_gives_the_clamped_initial_value() {
    for (input, taken) in VALUES {
        let mut bar = bar(input);
        let expected = ProgressMode::Determinate(taken.unwrap_or(0.0));
        assert_eq!(bar.mode(), expected, "new({input})");
        assert_draws_mode(&mut bar);
    }
}

#[test]
fn setters_give_the_mode_and_ignore_non_finite_values() {
    for (input, taken) in VALUES {
        for indeterminate in [false, true] {
            let mut bar = bar(0.7);
            if indeterminate {
                bar.set_indeterminate();
                bar.set_indeterminate();
                assert_eq!(bar.mode(), ProgressMode::Indeterminate);
            }
            let before = bar.mode();
            bar.set_progress(input);
            let expected = taken.map_or(before, ProgressMode::Determinate);
            assert_eq!(bar.mode(), expected, "{before:?}, set_progress({input})");
            assert_draws_mode(&mut bar);
        }
    }
}

#[test]
fn steps_never_change_the_mode() {
    let mut bar = bar(0.0);
    for (input, _) in VALUES.into_iter().chain([(0.9, None)]) {
        for indeterminate in [false, true] {
            bar.set_progress(input);
            if indeterminate {
                bar.set_indeterminate();
            }
            let mode = bar.mode();
            for dt in STEPS {
                bar.step(dt);
                assert_eq!(bar.mode(), mode, "step({dt})");
            }
            if let ProgressMode::Determinate(p) = mode {
                assert!((0.0..=1.0).contains(&p), "{p}");
            }
        }
    }
}
