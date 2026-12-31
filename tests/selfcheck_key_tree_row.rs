//! Keyboard operation of `GlassTreeRow`: a key must act like `toggle_expanded`, or do nothing.

use vitrum::KeyCode::{self, *};
use vitrum::components::{GlassTreeRow, UiRect};

const KEYS: [KeyCode; 4] = [Right, Left, Enter, Space];
const OTHER_KEYS: [KeyCode; 13] = [
    Up,
    Down,
    Home,
    End,
    Escape,
    Tab,
    Backspace,
    Delete,
    PageUp,
    PageDown,
    Char('a'),
    Char(' '),
    Char('1'),
];
const DT: f32 = 1.0 / 60.0;

fn row(expanded: bool, selected: bool) -> GlassTreeRow {
    GlassTreeRow::new(UiRect::new(3.0, 7.0, 200.0, 26.0), 2, expanded, selected)
}

/// Everything a caller can observe besides the spring.
fn seen(r: &GlassTreeRow) -> (bool, bool, usize, String) {
    (
        r.is_expanded(),
        r.is_selected(),
        r.depth(),
        format!("{:?}", r.lens_spec()),
    )
}

/// Steps both rows until they settle, requiring identical springs on every frame.
fn settle_alike(a: &mut GlassTreeRow, b: &mut GlassTreeRow) -> usize {
    for frame in 0..1000 {
        let moving = a.step(DT);
        assert_eq!(moving, b.step(DT), "frame {frame}");
        assert_eq!(format!("{a:?}"), format!("{b:?}"), "frame {frame}");
        if !moving {
            return frame;
        }
    }
    panic!("spring never settled");
}

#[test]
fn keys_against_both_states() {
    // (key, starting state, returned value)
    let table = [
        (Right, false, Some(true)),
        (Right, true, None),
        (Left, true, Some(false)),
        (Left, false, None),
        (Enter, false, Some(true)),
        (Enter, true, Some(false)),
        (Space, false, Some(true)),
        (Space, true, Some(false)),
    ];
    for (key, start, want) in table {
        for selected in [false, true] {
            let case = format!("{key:?} from {start}, selected {selected}");
            let mut keyed = row(start, selected);
            let mut twin = row(start, selected);
            assert_eq!(keyed.on_key(key), want, "{case}");
            if want.is_some() {
                twin.toggle_expanded();
            }
            assert_eq!(keyed.is_expanded(), want.unwrap_or(start), "{case}");
            assert_eq!(seen(&keyed), seen(&twin), "{case}");
            let frames = settle_alike(&mut keyed, &mut twin);
            assert_eq!(frames > 0, want.is_some(), "{case}");
        }
    }
}

#[test]
fn other_keys_do_nothing() {
    for key in OTHER_KEYS {
        for (expanded, selected) in [(false, false), (false, true), (true, false), (true, true)] {
            let mut r = row(expanded, selected);
            let before = format!("{r:?}");
            assert_eq!(r.on_key(key), None, "{key:?}");
            assert_eq!(format!("{r:?}"), before, "{key:?}");
            assert!(!r.step(DT), "{key:?}");
        }
    }
}

#[test]
fn keys_mid_animation_match_the_setter() {
    for first in KEYS {
        for second in KEYS {
            for start in [false, true] {
                let mut keyed = row(start, false);
                let mut twin = row(start, false);
                for key in [first, second] {
                    if keyed.on_key(key).is_some() {
                        twin.toggle_expanded();
                    }
                    for _ in 0..3 {
                        assert_eq!(keyed.step(DT), twin.step(DT));
                    }
                }
                settle_alike(&mut keyed, &mut twin);
            }
        }
    }
}

/// The state a key must lead to, taken from the unit's key table.
fn want(key: KeyCode, expanded: bool) -> bool {
    match key {
        Right => true,
        Left => false,
        Enter | Space => !expanded,
        _ => expanded,
    }
}

#[test]
fn every_character_is_ignored() {
    let mut tried = 0_u32;
    for c in '\0'..=char::MAX {
        for start in [false, true] {
            let mut r = row(start, false);
            assert_eq!(r.on_key(Char(c)), None, "{c:?}");
            assert_eq!(r.is_expanded(), start, "{c:?}");
            assert!(!r.step(DT), "{c:?}");
        }
        tried += 1;
    }
    assert_eq!(tried, 0x11_0000 - 0x800);
}

#[test]
fn every_short_sequence_follows_the_table() {
    let keys: Vec<KeyCode> = KEYS.into_iter().chain(OTHER_KEYS).collect();
    let n = keys.len();
    let mut tried = 0;
    for code in 0..n.pow(4) {
        let sequence = [0, 1, 2, 3].map(|i| keys[code / n.pow(i) % n]);
        for start in [false, true] {
            let mut r = row(start, false);
            let mut twin = row(start, false);
            let mut expanded = start;
            for (i, key) in sequence.into_iter().enumerate() {
                let next = want(key, expanded);
                let changed = (next != expanded).then_some(next);
                assert_eq!(r.on_key(key), changed, "{sequence:?} at {i} from {start}");
                if changed.is_some() {
                    twin.toggle_expanded();
                }
                r.set_selected(i % 2 == 0);
                twin.set_selected(i % 2 == 0);
                assert_eq!(r.step(DT), twin.step(DT), "{sequence:?}");
                assert_eq!(format!("{r:?}"), format!("{twin:?}"), "{sequence:?}");
                expanded = next;
            }
        }
        tried += 1;
    }
    assert_eq!(tried, 17 * 17 * 17 * 17);
}

#[test]
fn extreme_depth_and_bounds() {
    let sizes = [0.0, -5.0, f32::MAX, f32::INFINITY, f32::NAN];
    let mut tried = 0;
    for depth in [0, 1, usize::MAX] {
        for size in sizes {
            for key in KEYS {
                for start in [false, true] {
                    let bounds = UiRect::new(size, size, size, size);
                    let mut r = GlassTreeRow::new(bounds, depth, start, false);
                    let next = want(key, start);
                    assert_eq!(r.on_key(key), (next != start).then_some(next));
                    assert_eq!(r.depth(), depth);
                    tried += 1;
                }
            }
        }
    }
    assert_eq!(tried, 3 * 5 * 4 * 2);
}
