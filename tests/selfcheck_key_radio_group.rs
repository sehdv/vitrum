//! Keyboard operation of the radio group.

use vitrum::KeyCode;
use vitrum::components::{GlassRadioGroup, UiRect};

use KeyCode::{Down, End, Home, Left, Right, Up};

const UNUSED: [KeyCode; 9] = [
    KeyCode::Char('a'),
    KeyCode::Enter,
    KeyCode::Escape,
    KeyCode::Tab,
    KeyCode::Space,
    KeyCode::Backspace,
    KeyCode::PageUp,
    KeyCode::PageDown,
    KeyCode::Delete,
];

fn group(count: usize, selected: usize) -> GlassRadioGroup {
    GlassRadioGroup::new(UiRect::new(10.0, 20.0, 140.0, 120.0), count, selected)
}

/// Both controls show the same state now and on every following frame.
fn assert_same_motion(a: &mut GlassRadioGroup, b: &mut GlassRadioGroup, case: &str) {
    assert_eq!(a.selected(), b.selected(), "{case}");
    for _ in 0..90 {
        assert_eq!(a.lens_spec().y, b.lens_spec().y, "{case}");
        assert_eq!(a.step(1.0 / 60.0), b.step(1.0 / 60.0), "{case}");
    }
}

#[test]
fn every_key_from_every_option_matches_the_setter() {
    let keys = [Down, Right, Up, Left, Home, End].into_iter().chain(UNUSED);
    for key in keys {
        // `new` clamps a count of 0 and an initial index past the end.
        for count in [0, 1, 2, 5] {
            for initial in [0, 1, 2, 3, 4, usize::MAX] {
                let n = count.max(1);
                let from = initial.min(n - 1);
                let to = match key {
                    Down | Right => (from + 1) % n,
                    Up | Left => (from + n - 1) % n,
                    Home => 0,
                    End => n - 1,
                    _ => from,
                };
                let case = format!("{key:?}, count {count}, from {from}");
                let mut keyed = group(count, initial);
                let mut set = keyed.clone();
                assert_eq!(keyed.on_key(key), (to != from).then_some(to), "{case}");
                if to != from {
                    set.select(to);
                }
                assert_eq!(keyed.selected(), to, "{case}");
                assert_same_motion(&mut keyed, &mut set, &case);
            }
        }
    }
}

#[test]
fn keys_pressed_mid_flight() {
    let mut keyed = group(5, 0);
    keyed.select(3);
    for _ in 0..5 {
        keyed.step(1.0 / 60.0);
    }
    let mut set = keyed.clone();
    for key in UNUSED {
        assert_eq!(keyed.on_key(key), None, "{key:?}");
    }
    assert_same_motion(&mut keyed.clone(), &mut set.clone(), "unused keys");

    for (key, to) in [
        (Down, 4),
        (Right, 0),
        (Left, 4),
        (Up, 3),
        (Home, 0),
        (End, 4),
    ] {
        assert_eq!(keyed.on_key(key), Some(to), "{key:?}");
        set.select(to);
        keyed.step(1.0 / 60.0);
        set.step(1.0 / 60.0);
        assert_eq!(keyed.lens_spec().y, set.lens_spec().y, "{key:?}");
    }
    assert_same_motion(&mut keyed, &mut set, "after the keys");
}

#[test]
fn every_short_key_sequence_follows_the_model() {
    let keys = [Down, Right, Up, Left, Home, End, KeyCode::Space];
    let mut cases = 0;
    for count in 1..=6usize {
        for start in 0..count {
            for code in 0..keys.len().pow(4) {
                let mut rg = group(count, start);
                let mut model = start;
                for step in 0..4 {
                    let key = keys[code / keys.len().pow(step) % keys.len()];
                    let before = model;
                    model = match key {
                        Down | Right => (model + 1) % count,
                        Up | Left => (model + count - 1) % count,
                        Home => 0,
                        End => count - 1,
                        _ => model,
                    };
                    let case =
                        format!("count {count}, start {start}, sequence {code}, step {step}");
                    assert_eq!(rg.on_key(key), (model != before).then_some(model), "{case}");
                    assert_eq!(rg.selected(), model, "{case}");
                    rg.step(1.0 / 60.0);
                    cases += 1;
                }
            }
        }
    }
    assert_eq!(cases, 21 * 2401 * 4);
}

#[test]
fn huge_counts_and_flat_bounds_do_not_overflow() {
    for count in [7, 1000, usize::MAX] {
        for height in [0.0, -5.0, 1.0e9] {
            let bounds = UiRect::new(0.0, 0.0, 140.0, height);
            let mut rg = GlassRadioGroup::new(bounds, count, usize::MAX);
            let last = count - 1;
            for (key, to) in [
                (Down, 0),
                (Up, last),
                (Right, 0),
                (Left, last),
                (Home, 0),
                (End, last),
                (Up, last - 1),
                (Down, last),
            ] {
                assert_eq!(rg.on_key(key), Some(to), "{key:?}, count {count}");
                rg.step(1.0 / 60.0);
                assert_eq!(rg.selected(), to, "{key:?}, count {count}");
            }
        }
    }
}
