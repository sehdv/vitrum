//! Keyboard operation of `GlassDial`.

use vitrum::KeyCode;
use vitrum::components::{GlassDial, PointerEvent};

const STEPS: [(KeyCode, f32); 8] = [
    (KeyCode::Right, 0.01),
    (KeyCode::Up, 0.01),
    (KeyCode::Left, -0.01),
    (KeyCode::Down, -0.01),
    (KeyCode::PageUp, 0.1),
    (KeyCode::PageDown, -0.1),
    (KeyCode::Home, -1.0),
    (KeyCode::End, 1.0),
];

fn dial(value: f32) -> GlassDial {
    GlassDial::new(30.0, 30.0, 24.0, value)
}

fn settle(d: &mut GlassDial) {
    for _ in 0..600 {
        d.step(1.0 / 60.0);
    }
}

#[test]
fn each_key_moves_by_its_step_and_stops_at_the_ends() {
    for start in [0.0_f32, 0.005, 0.5, 0.995, 1.0] {
        for (key, delta) in STEPS {
            let what = format!("{key:?} from {start}");
            let want = (start + delta).clamp(0.0, 1.0);
            let mut d = dial(start);
            let got = d.on_key(key);
            assert!((d.value() - want).abs() < 1e-5, "{what}: {}", d.value());
            assert_eq!(got, (want != start).then(|| d.value()), "{what}");
        }
    }
}

#[test]
fn repeated_steps_reach_the_exact_ends() {
    for (key, start, end, presses) in [
        (KeyCode::Right, 0.0, 1.0, 100),
        (KeyCode::Up, 0.0, 1.0, 100),
        (KeyCode::Left, 1.0, 0.0, 100),
        (KeyCode::Down, 1.0, 0.0, 100),
        (KeyCode::PageUp, 0.0, 1.0, 10),
        (KeyCode::PageDown, 1.0, 0.0, 10),
    ] {
        let mut d = dial(start);
        for i in 0..presses {
            assert!(d.on_key(key).is_some(), "{key:?} press {i}");
        }
        assert_eq!(d.value(), end, "{key:?}");
        assert_eq!(d.on_key(key), None, "{key:?} past the end");
    }
}

#[test]
fn key_animates_like_set_value() {
    for (key, _) in STEPS {
        let mut keyed = dial(0.5);
        let mut set = dial(0.5);
        keyed.on_key(key);
        set.set_value(keyed.value());
        assert!(keyed.step(1.0 / 60.0), "{key:?}");
        set.step(1.0 / 60.0);
        assert_eq!(keyed.angle_radians(), set.angle_radians(), "{key:?}");
        settle(&mut keyed);
        settle(&mut set);
        assert_eq!(keyed.angle_radians(), set.angle_radians(), "{key:?}");
    }
}

#[test]
fn other_keys_and_ends_change_nothing() {
    use KeyCode::{Backspace, Char, Delete, Enter, Escape, Space, Tab};
    let ignored = [Enter, Space, Tab, Escape, Char('a'), Backspace, Delete];
    let cases = ignored
        .map(|k| (0.5, k))
        .into_iter()
        .chain([(1.0, KeyCode::End), (0.0, KeyCode::Home)]);
    for (start, key) in cases {
        let mut d = dial(start);
        let angle = d.angle_radians();
        assert_eq!(d.on_key(key), None, "{key:?}");
        assert_eq!(d.value(), start, "{key:?}");
        assert!(!d.step(1.0 / 60.0), "{key:?}");
        assert_eq!(d.angle_radians(), angle, "{key:?}");
    }
}

#[test]
fn bad_construction_and_pointer_use_stay_in_range() {
    for start in [f32::NAN, f32::INFINITY, -5.0, 5.0] {
        for (key, _) in STEPS {
            let mut d = GlassDial::new(f32::NAN, f32::NAN, f32::NAN, start);
            d.on_key(key);
            assert!((0.0..=1.0).contains(&d.value()), "{key:?} from {start}");
        }
    }
    // A drag after a key starts from the keyed value.
    let mut d = dial(0.5);
    d.on_key(KeyCode::PageUp);
    d.on_pointer(PointerEvent::Down { x: 30.0, y: 30.0 });
    let got = d.on_pointer(PointerEvent::Move { x: 48.0, y: 30.0 });
    assert!((got.expect("drag") - 0.7).abs() < 1e-5);
}

/// Starts across the whole range, plus the values beside both ends.
fn grid() -> Vec<f32> {
    let mut starts: Vec<f32> = (0..=997u16).map(|i| f32::from(i) / 997.0).collect();
    starts.extend([
        -0.0,
        f32::MIN_POSITIVE,
        5e-5,
        2e-4,
        0.009,
        0.01,
        0.1,
        0.9,
        0.99,
        0.991,
        1.0 - 2e-4,
        1.0 - 5e-5,
        1.0 - f32::EPSILON,
    ]);
    starts
}

#[test]
fn any_start_follows_the_step_table() {
    let mut cases = 0;
    for start in grid() {
        for (key, delta) in STEPS {
            let what = format!("{key:?} from {start}");
            let mut d = dial(start);
            let got = d.on_key(key);
            let want = (start + delta).clamp(0.0, 1.0);
            assert!((d.value() - want).abs() <= 1.1e-4, "{what}: {}", d.value());
            assert!((0.0..=1.0).contains(&d.value()), "{what}");
            assert_eq!(got, (d.value() != start).then(|| d.value()), "{what}");
            cases += 1;
        }
    }
    assert_eq!(cases, 1011 * 8);
}

#[test]
fn held_keys_end_exactly_and_then_report_nothing() {
    for start in grid() {
        for (key, end, most) in [
            (KeyCode::Right, 1.0, 101),
            (KeyCode::Left, 0.0, 101),
            (KeyCode::PageUp, 1.0, 11),
            (KeyCode::PageDown, 0.0, 11),
        ] {
            let mut d = dial(start);
            let mut presses = 0;
            while d.on_key(key).is_some() {
                presses += 1;
                assert!(presses <= most, "{key:?} from {start}");
            }
            assert_eq!(d.value(), end, "{key:?} from {start}");
        }
    }
}

#[test]
fn a_key_at_the_end_leaves_a_moving_spring_alone() {
    for (key, end) in [(KeyCode::End, 1.0), (KeyCode::Home, 0.0)] {
        let mut keyed = dial(0.5);
        keyed.set_value(end);
        keyed.step(1.0 / 60.0);
        let mut twin = keyed.clone();
        assert_eq!(keyed.on_key(key), None);
        for _ in 0..30 {
            assert_eq!(keyed.step(1.0 / 60.0), twin.step(1.0 / 60.0), "{key:?}");
            assert_eq!(keyed.angle_radians(), twin.angle_radians(), "{key:?}");
        }
    }
}
