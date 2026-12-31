//! The gauge tells its value and range, as a screen reader needs them.

use vitrum::components::GlassGauge;

const NAN: f32 = f32::NAN;
const INF: f32 = f32::INFINITY;
const MAX: f32 = f32::MAX;

fn state(g: &GlassGauge) -> [f32; 3] {
    [g.value(), g.min(), g.max()]
}

#[test]
fn new_gives_the_range_and_the_clamped_initial_value() {
    // (min, max, initial) -> [value, min, max]
    let cases = [
        ((0.0, 240.0, 100.0), [100.0, 0.0, 240.0]),
        ((0.0, 240.0, 0.1), [0.1, 0.0, 240.0]),
        ((-40.0, 120.0, -7.3), [-7.3, -40.0, 120.0]),
        ((10.0, 20.0, 5.0), [10.0, 10.0, 20.0]),
        ((10.0, 20.0, 25.0), [20.0, 10.0, 20.0]),
        ((10.0, 20.0, NAN), [10.0, 10.0, 20.0]),
        ((10.0, 20.0, INF), [10.0, 10.0, 20.0]),
        ((10.0, 20.0, -INF), [10.0, 10.0, 20.0]),
        ((240.0, 0.0, 100.0), [240.0, 240.0, 241.0]),
        ((5.0, 5.0, 9.0), [6.0, 5.0, 6.0]),
        ((NAN, 50.0, 7.0), [7.0, 0.0, 50.0]),
        ((INF, 50.0, 7.0), [7.0, 0.0, 50.0]),
        ((-INF, 50.0, -7.0), [0.0, 0.0, 50.0]),
        ((10.0, NAN, 70.0), [70.0, 10.0, 100.0]),
        ((10.0, INF, 700.0), [100.0, 10.0, 100.0]),
        ((10.0, -INF, 70.0), [70.0, 10.0, 100.0]),
        ((-MAX, MAX, 3.5), [3.5, -MAX, MAX]),
        ((1e20, 0.0, 0.0), [1e20, 1e20, 1e20]),
    ];
    for ((min, max, initial), expected) in cases {
        let g = GlassGauge::new(80.0, 80.0, 40.0, min, max, initial);
        assert_eq!(state(&g), expected, "new({min}, {max}, {initial})");
    }
}

#[test]
fn set_value_is_told_at_once_and_steps_do_not_change_it() {
    // (min, max, set) -> value; `None` keeps the value from before.
    let cases = [
        (0.0, 240.0, 100.0, Some(100.0)),
        (0.0, 240.0, 0.1, Some(0.1)),
        (0.0, 240.0, -1.0, Some(0.0)),
        (0.0, 240.0, 1e30, Some(240.0)),
        (0.0, 240.0, NAN, None),
        (0.0, 240.0, INF, None),
        (0.0, 240.0, -INF, None),
        (-MAX, MAX, MAX, Some(MAX)),
        (-MAX, MAX, -MAX, Some(-MAX)),
        (-MAX, MAX, 12.0, Some(12.0)),
    ];
    for (min, max, set, expected) in cases {
        let mut g = GlassGauge::new(80.0, 80.0, 40.0, min, max, 60.0);
        let want = [expected.unwrap_or(g.value()), g.min(), g.max()];
        g.set_value(set);
        assert_eq!(state(&g), want, "set_value({set}) in [{min}, {max}]");
        for dt in [1.0 / 60.0, NAN, -1.0, 0.0, INF, 1e9] {
            g.step(dt);
            assert_eq!(state(&g), want, "step({dt}) after set_value({set})");
        }
    }
}

#[test]
fn the_needle_settles_on_the_value_told() {
    let mut g = GlassGauge::new(80.0, 80.0, 40.0, -40.0, 120.0, 0.0);
    for set in [100.0, -40.0, 500.0, NAN, 33.3] {
        g.set_value(set);
        for _ in 0..300 {
            g.step(1.0 / 60.0);
        }
        let share = (g.value() - g.min()) / (g.max() - g.min());
        assert!((g.normalized() - share).abs() < 1e-3, "after {set}");
    }
}
