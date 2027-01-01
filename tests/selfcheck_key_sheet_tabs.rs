//! Keyboard operation of the vertical sheet tab rail.

use vitrum::KeyCode;
use vitrum::components::{GlassSheetTabs, PointerEvent, UiRect};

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

const DT: f32 = 1.0 / 60.0;

/// A rail of `count` rows with row `from` selected and the pill at rest or gliding there.
fn rail(count: usize, from: usize) -> GlassSheetTabs {
    let mut rail = GlassSheetTabs::new(UiRect::new(16.0, 40.0, 180.0, 300.0), 36.0, 6.0, count);
    rail.select(from);
    rail
}

fn target(key: KeyCode, from: usize, n: usize) -> usize {
    match key {
        Down | Right => (from + 1) % n,
        Up | Left => (from + n - 1) % n,
        Home => 0,
        End => n - 1,
        _ => from,
    }
}

/// Both rails show the same state now and on every following frame.
fn assert_same_motion(a: &mut GlassSheetTabs, b: &mut GlassSheetTabs, case: &str) {
    assert_eq!(a.active(), b.active(), "{case}");
    for _ in 0..90 {
        assert_eq!(a.active_lens().y, b.active_lens().y, "{case}");
        assert_eq!(a.step(DT), b.step(DT), "{case}");
    }
}

#[test]
fn every_key_from_every_row_matches_the_setter_and_the_pointer() {
    let keys = [Down, Right, Up, Left, Home, End].into_iter().chain(UNUSED);
    for key in keys {
        // `new` raises a count of 0 to 1 and `select` clamps the row.
        for count in [0, 1, 2, 5] {
            for initial in [0, 1, 2, 3, 4, usize::MAX] {
                // Settled pill, and a pill still gliding towards `initial`.
                for frames in [0, 3, 200] {
                    let n = count.max(1);
                    let from = initial.min(n - 1);
                    let to = target(key, from, n);
                    let case = format!("{key:?}, count {count}, from {from}, frames {frames}");
                    let mut keyed = rail(count, initial);
                    for _ in 0..frames {
                        keyed.step(DT);
                    }
                    let mut set = keyed.clone();
                    let mut clicked = keyed.clone();
                    let changed = (to != from).then_some(to);
                    assert_eq!(keyed.on_key(key), changed, "{case}");
                    assert_eq!(keyed.active(), to, "{case}");
                    if to != from {
                        set.select(to);
                        // Rows start 42 apart from y = 40; click the middle of row `to`.
                        let y = 40.0 + to as f32 * 42.0 + 18.0;
                        let down = PointerEvent::Down { x: 80.0, y };
                        assert_eq!(clicked.on_pointer(down), changed, "{case}");
                        assert_same_motion(&mut keyed.clone(), &mut clicked, &case);
                    }
                    assert_same_motion(&mut keyed, &mut set, &case);
                }
            }
        }
    }
}

#[test]
fn key_runs_mid_glide_stay_in_range_and_match_the_setter() {
    let keys: Vec<KeyCode> = [Down, Right, Up, Left, Home, End]
        .into_iter()
        .chain(UNUSED)
        .collect();
    for count in [0, 1, 2, 3, 7] {
        let mut keyed = rail(count, usize::MAX);
        let mut set = keyed.clone();
        let n = count.max(1);
        for i in 0..2000 {
            let key = keys[(i * 7 + i / 11) % keys.len()];
            let from = keyed.active();
            let to = target(key, from, n);
            let case = format!("{key:?}, count {count}, press {i}");
            assert_eq!(keyed.on_key(key), (to != from).then_some(to), "{case}");
            if to != from {
                set.select(to);
            }
            assert_eq!(keyed.active(), to, "{case}");
            assert_eq!(keyed.step(DT), set.step(DT), "{case}");
            assert_eq!(keyed.active_lens().y, set.active_lens().y, "{case}");
        }
    }
}

#[test]
fn huge_counts_and_broken_geometry_never_panic_or_leave_the_range() {
    let odd = [
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
        -1.0e30,
        0.0,
        1.0e30,
    ];
    for count in [0, 1, 8, 1000, usize::MAX - 1, usize::MAX] {
        for v in odd {
            let n = count.max(1);
            let case = format!("count {count}, value {v}");
            let mut rail = GlassSheetTabs::new(UiRect::new(v, v, v, v), v, v, count);
            // Ends and wraps at any size: each step undoes the one before it.
            let steps = [
                (Home, None),
                (Up, (n > 1).then(|| n - 1)),
                (Down, (n > 1).then_some(0)),
                (End, (n > 1).then(|| n - 1)),
                (End, None),
                (Right, (n > 1).then_some(0)),
                (Left, (n > 1).then(|| n - 1)),
                (Home, (n > 1).then_some(0)),
                (Home, None),
                (Down, (n > 1).then_some(1)),
                (Up, (n > 1).then_some(0)),
            ];
            for (key, expected) in steps {
                assert_eq!(rail.on_key(key), expected, "{key:?}, {case}");
                assert!(rail.active() < n, "{key:?}, {case}");
                rail.step(DT);
            }
        }
    }
}
