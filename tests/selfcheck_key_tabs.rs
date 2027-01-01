//! Keyboard operation of `GlassSegmentedTabs`: a key must act like a click on its target tab.

use vitrum::KeyCode::{self, *};
use vitrum::components::{GlassSegmentedTabs, PointerEvent, UiRect};

const KEYS: [KeyCode; 6] = [Right, Down, Left, Up, Home, End];
const OTHER_KEYS: [KeyCode; 11] = [
    Enter,
    Space,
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
const WIDTH: f32 = 420.0;

fn tabs(count: usize, selected: usize) -> GlassSegmentedTabs {
    GlassSegmentedTabs::new(UiRect::new(10.0, 20.0, WIDTH, 44.0), count, selected)
}

/// The expected tab after `key`.
fn model(count: usize, from: usize, key: KeyCode) -> usize {
    let last = count - 1;
    match key {
        Right | Down if from == last => 0,
        Right | Down => from + 1,
        Left | Up if from == 0 => last,
        Left | Up => from - 1,
        Home => 0,
        End => last,
        _ => from,
    }
}

fn click(t: &mut GlassSegmentedTabs, count: usize, index: usize) -> Option<usize> {
    let x = 10.0 + WIDTH * (index as f32 + 0.5) / count as f32;
    t.on_pointer(PointerEvent::Down { x, y: 42.0 })
}

fn pill(t: &GlassSegmentedTabs) -> [f32; 5] {
    let l = t.active_lens();
    [l.x, l.y, l.width, l.height, l.corner_radius]
}

fn assert_same(keyed: &mut GlassSegmentedTabs, clicked: &mut GlassSegmentedTabs, case: &str) {
    assert_eq!(keyed.selected(), clicked.selected(), "{case}");
    assert_eq!(pill(keyed), pill(clicked), "{case}");
    for frame in 0..120 {
        assert_eq!(keyed.step(1.0 / 60.0), clicked.step(1.0 / 60.0), "{case}");
        assert_eq!(pill(keyed), pill(clicked), "{case}, frame {frame}");
    }
}

#[test]
fn every_key_matches_a_click_on_its_target() {
    for count in [1, 2, 3, 7] {
        for from in 0..count {
            for key in KEYS {
                let case = format!("{key:?} from {from} of {count}");
                let (mut keyed, mut clicked) = (tabs(count, from), tabs(count, from));
                let to = model(count, from, key);
                assert_eq!(keyed.on_key(key), (to != from).then_some(to), "{case}");
                assert_eq!(keyed.selected(), to, "{case}");
                click(&mut clicked, count, to);
                assert_same(&mut keyed, &mut clicked, &case);
            }
        }
    }
}

#[test]
fn keys_while_the_pill_slides_match_clicks() {
    let (mut keyed, mut clicked) = (tabs(5, 0), tabs(5, 0));
    let mut at = 0;
    let keys = [
        End, Left, Left, Right, Home, Up, Down, Down, Enter, End, End,
    ];
    for (turn, key) in keys.into_iter().cycle().take(200).enumerate() {
        let to = model(5, at, key);
        assert_eq!(keyed.on_key(key), (to != at).then_some(to), "turn {turn}");
        click(&mut clicked, 5, to);
        at = to;
        for _ in 0..turn % 4 {
            keyed.step(1.0 / 60.0);
            clicked.step(1.0 / 60.0);
        }
        assert_eq!(keyed.selected(), at, "turn {turn}");
        assert_eq!(pill(&keyed), pill(&clicked), "turn {turn}");
    }
    assert_same(&mut keyed, &mut clicked, "after the sequence");
}

#[test]
fn unused_keys_and_ends_change_nothing() {
    let idle = OTHER_KEYS
        .iter()
        .map(|&key| (3, 1, key))
        .chain([(3, 0, Home), (3, 2, End)])
        .chain(KEYS.map(|key| (1, 0, key)))
        .chain(KEYS.map(|key| (0, 0, key)));
    for (count, from, key) in idle {
        let case = format!("{key:?} from {from} of {count}");
        let mut t = tabs(count, from);
        let before = pill(&t);
        assert_eq!(t.on_key(key), None, "{case}");
        assert_eq!(t.selected(), from, "{case}");
        assert!(!t.step(1.0 / 60.0), "{case}");
        assert_eq!(pill(&t), before, "{case}");
    }
}

#[test]
fn keys_leave_hover_and_pointer_alone() {
    let mut t = tabs(3, 0);
    t.on_pointer(PointerEvent::Move { x: 220.0, y: 42.0 });
    for key in KEYS.into_iter().chain(OTHER_KEYS) {
        t.on_key(key);
        assert_eq!(t.hovered(), Some(1), "{key:?}");
    }
    t.on_key(Home);
    assert_eq!(click(&mut t, 3, 2), Some(2));
    assert_eq!(t.on_key(Right), Some(0));
}

#[test]
fn extreme_sizes_and_bounds_never_overflow() {
    for count in [usize::MAX, usize::MAX - 1] {
        let last = count - 1;
        for from in [0, 1, last - 1, last] {
            for key in KEYS {
                let mut t = tabs(count, from);
                t.on_key(key);
                assert_eq!(t.selected(), model(count, from, key), "{key:?} from {from}");
            }
        }
    }
    for size in [0.0, -5.0, f32::NAN, f32::INFINITY] {
        let mut t = GlassSegmentedTabs::new(UiRect::new(size, size, size, size), 3, 0);
        assert_eq!(t.on_key(Left), Some(2), "{size}");
        assert_eq!(t.on_key(Right), Some(0), "{size}");
        t.step(1.0 / 60.0);
    }
}

/// Every count, many bar shapes and a long mixed run of keys and pointer events.
#[test]
fn random_runs_match_the_model_and_a_clicked_twin() {
    let all: Vec<KeyCode> = KEYS.into_iter().chain(OTHER_KEYS).collect();
    let shapes = [
        (10.0, 20.0, 420.0, 44.0),
        (-300.5, -7.25, 1280.0, 12.0),
        (0.0, 0.0, 97.3, 96.0),
        (4000.0, 2000.0, 333.0, 1.0),
    ];
    let mut seed = 0x2545_f491_u32;
    let mut next = move |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed as usize % n
    };
    let mut cases = 0;
    for (x, y, width, height) in shapes {
        for count in 1..=40 {
            let bounds = UiRect::new(x, y, width, height);
            let start = next(count);
            let mut keyed = GlassSegmentedTabs::new(bounds, count, start);
            let mut clicked = GlassSegmentedTabs::new(bounds, count, start);
            let mut at = start;
            for turn in 0..60 {
                let key = all[next(all.len())];
                let to = model(count, at, key);
                let case = format!("{key:?} from {at} of {count}, {width}x{height}, turn {turn}");
                assert_eq!(keyed.on_key(key), (to != at).then_some(to), "{case}");
                if to != at {
                    let px = x + width * (to as f32 + 0.5) / count as f32;
                    let py = y + height * 0.5;
                    let down = PointerEvent::Down { x: px, y: py };
                    assert_eq!(clicked.on_pointer(down), Some(to), "{case}");
                }
                at = to;
                if turn % 7 == 0 {
                    let event = if turn % 2 == 0 {
                        PointerEvent::Leave
                    } else {
                        PointerEvent::Move {
                            x: x + width * 0.5,
                            y: y + height * 0.5,
                        }
                    };
                    keyed.on_pointer(event);
                    clicked.on_pointer(event);
                }
                for _ in 0..next(4) {
                    assert_eq!(keyed.step(1.0 / 60.0), clicked.step(1.0 / 60.0), "{case}");
                }
                assert_eq!(keyed.selected(), at, "{case}");
                assert_eq!(keyed.hovered(), clicked.hovered(), "{case}");
                assert_eq!(pill(&keyed), pill(&clicked), "{case}");
                cases += 1;
            }
        }
    }
    assert_eq!(cases, 4 * 40 * 60);
}

/// Rules that hold for any tab bar, whatever the implementation.
#[test]
fn round_trips_and_repeats() {
    for count in 1..=40 {
        for from in 0..count {
            let mut t = tabs(count, from);
            for (there, back) in [(Right, Left), (Down, Up), (Left, Right), (Up, Down)] {
                t.on_key(there);
                t.on_key(back);
                assert_eq!(t.selected(), from, "{there:?} then {back:?} of {count}");
            }
            for key in [Right, Down, Left, Up] {
                for _ in 0..count {
                    assert_eq!(t.on_key(key).is_some(), count > 1, "{key:?} of {count}");
                }
                assert_eq!(t.selected(), from, "full circle with {key:?} of {count}");
            }
            for key in [Home, End] {
                t.on_key(key);
                assert_eq!(t.on_key(key), None, "{key:?} twice of {count}");
            }
        }
    }
}
