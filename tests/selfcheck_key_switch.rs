//! Keyboard operation of `GlassSwitch`.

use vitrum::KeyCode::{self, *};
use vitrum::components::{GlassSwitch, PointerEvent, UiRect};

const UNUSED: [KeyCode; 7] = [Tab, Escape, Char(' '), Backspace, PageUp, PageDown, Delete];
const ALL: [KeyCode; 15] = [
    Space,
    Enter,
    Left,
    Up,
    Right,
    Down,
    Home,
    End,
    Tab,
    Escape,
    Char(' '),
    Backspace,
    PageUp,
    PageDown,
    Delete,
];

fn switch(count: usize, selected: usize) -> GlassSwitch {
    GlassSwitch::multi(UiRect::new(0.0, 0.0, 280.0, 32.0), count, selected)
}

fn settle(sw: &mut GlassSwitch) {
    for _ in 0..180 {
        sw.step(1.0 / 60.0);
    }
}

/// Where `key` must leave a switch of `count` options that is at `from`.
fn expected(count: usize, from: usize, key: KeyCode) -> usize {
    match key {
        Space | Enter => (from + 1) % count,
        Left | Up => from.saturating_sub(1),
        Right | Down => (from + 1).min(count - 1),
        Home => 0,
        End => count - 1,
        _ => from,
    }
}

#[test]
fn two_options_follow_the_key_table() {
    let cases = [
        (false, Space, Some(true)),
        (true, Space, Some(false)),
        (false, Enter, Some(true)),
        (true, Enter, Some(false)),
        (false, Right, Some(true)),
        (false, Down, Some(true)),
        (false, End, Some(true)),
        (true, Left, Some(false)),
        (true, Up, Some(false)),
        (true, Home, Some(false)),
        (true, Right, None),
        (true, Down, None),
        (true, End, None),
        (false, Left, None),
        (false, Up, None),
        (false, Home, None),
    ];
    for (start, key, want) in cases {
        let mut sw = GlassSwitch::new(UiRect::new(0.0, 0.0, 60.0, 32.0), start);
        assert_eq!(sw.on_key(key), want, "{start} {key:?}");
        assert_eq!(sw.is_checked(), want.unwrap_or(start), "{start} {key:?}");
    }
}

#[test]
fn every_key_from_every_position_of_every_size() {
    for count in [2, 3, 4, 7] {
        for from in 0..count {
            for key in ALL {
                let to = expected(count, from, key);
                let case = format!("{count} {from} {key:?}");
                let (mut a, mut b) = (switch(count, from), switch(count, from));
                assert_eq!(a.on_key(key), (to != from).then_some(to > 0), "{case}");
                assert_eq!(b.on_key_multi(key), (to != from).then_some(to), "{case}");
                for mut sw in [a, b] {
                    assert_eq!((sw.selected(), sw.is_checked()), (to, to > 0), "{case}");
                    settle(&mut sw);
                    assert!((sw.position() - to as f32).abs() < 0.01, "{case}");
                }
            }
        }
    }
}

#[test]
fn a_key_ends_in_the_same_state_as_the_matching_click() {
    for count in [2, 3, 4, 7] {
        for from in 0..count {
            for key in ALL {
                let to = expected(count, from, key);
                let (mut keyed, mut clicked) = (switch(count, from), switch(count, from));
                keyed.on_key_multi(key);
                let x = (to as f32 + 0.5) * 280.0 / count as f32;
                clicked.on_pointer_multi(PointerEvent::Down { x, y: 16.0 });
                clicked.on_pointer_multi(PointerEvent::Up { x, y: 16.0 });
                settle(&mut keyed);
                settle(&mut clicked);
                let (k, c) = (keyed.thumb_lens(), clicked.thumb_lens());
                assert!((k.x - c.x).abs() < 0.1, "{count} {from} {key:?}");
                assert!((k.width - c.width).abs() < 0.1, "{count} {from} {key:?}");
                assert!((k.rim_boost - c.rim_boost).abs() < f32::EPSILON);
            }
        }
    }
}

#[test]
fn a_key_adds_no_press_or_swell() {
    let mut sw = switch(3, 0);
    let width = sw.thumb_lens().width;
    let rim = sw.thumb_lens().rim_boost;
    assert_eq!(sw.on_key(Home), None);
    assert!(!sw.step(1.0 / 60.0), "an ignored key starts no animation");
    sw.on_key(End);
    settle(&mut sw);
    assert!((sw.thumb_lens().width - width).abs() < 0.1);
    assert!((sw.thumb_lens().rim_boost - rim).abs() < f32::EPSILON);
}

#[test]
fn space_cycles_back_to_the_start() {
    let mut sw = switch(4, 0);
    let seen: Vec<_> = (0..4).map(|_| sw.on_key_multi(Space)).collect();
    assert_eq!(seen, [Some(1), Some(2), Some(3), Some(0)]);
}

#[test]
fn unused_keys_leave_a_dragged_thumb_alone() {
    let mut sw = switch(4, 1);
    sw.on_pointer_multi(PointerEvent::Down { x: 100.0, y: 16.0 });
    sw.on_pointer_multi(PointerEvent::Move { x: 200.0, y: 16.0 });
    settle(&mut sw);
    let position = sw.position();
    for key in UNUSED {
        assert_eq!(sw.on_key_multi(key), None);
    }
    settle(&mut sw);
    assert!((sw.position() - position).abs() < 0.01);
}

#[test]
fn counts_below_two_are_usable() {
    for count in [0, 1] {
        for key in ALL {
            let mut sw = switch(count, 5);
            sw.on_key(key);
            sw.set_option_count(count);
            sw.on_key_multi(key);
            assert!(sw.selected() < 2);
        }
    }
}

#[test]
fn any_history_matches_the_same_history_driven_by_select_and_scroll() {
    // The oracle is the code that existed before keys: `select` and `on_scroll`.
    let mut seed = 0x2545_f491_u64;
    let mut roll = |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % n as u64) as usize
    };
    let chars = ['\r', '\n', ' ', '\t', 'h', '\u{e9}', '\u{1f600}', '\0'];
    let mut run = 0;
    for _ in 0..200 {
        let count = 2 + roll(8);
        let (mut keyed, mut twin) = (switch(count, roll(count)), switch(count, 0));
        twin.select(keyed.selected());
        settle(&mut twin);
        for _ in 0..80 {
            run += 1;
            let key = match roll(ALL.len() + 1) {
                i if i < ALL.len() => ALL[i],
                _ => Char(chars[roll(chars.len())]),
            };
            let (from, count) = (twin.selected(), twin.option_count());
            match key {
                Left | Up => drop(twin.on_scroll(-1.0)),
                Right | Down => drop(twin.on_scroll(1.0)),
                Space | Enter => twin.select(if from + 1 == count { 0 } else { from + 1 }),
                Home if from != 0 => twin.select(0),
                End if from + 1 != count => twin.select(count - 1),
                _ => {}
            }
            let case = format!("{count} {from} {key:?}");
            let changed = twin.selected() != from;
            assert_eq!(
                keyed.on_key_multi(key),
                changed.then(|| twin.selected()),
                "{case}"
            );
            let dt = [0.0, 0.004, 1.0 / 60.0, 0.1][roll(4)];
            assert_eq!(keyed.step(dt), twin.step(dt), "{case}");
            assert_eq!(keyed.thumb_lens(), twin.thumb_lens(), "{case}");
            assert_eq!(keyed.is_checked(), twin.is_checked(), "{case}");
            if roll(20) == 0 {
                let count = roll(10);
                keyed.set_option_count(count);
                twin.set_option_count(count);
            }
        }
    }
    assert_eq!(run, 16_000);
}

#[test]
fn huge_option_counts_do_not_overflow() {
    let max = usize::MAX;
    let cases = [
        (max - 1, Space, Some(0)),
        (max - 1, Right, None),
        (max - 1, End, None),
        (max - 2, Down, Some(max - 1)),
        (0, End, Some(max - 1)),
        (0, Left, None),
    ];
    for (from, key, want) in cases {
        assert_eq!(switch(max, from).on_key_multi(key), want, "{from} {key:?}");
    }
}

#[test]
fn a_key_during_a_press_is_followed_by_a_normal_release() {
    let mut sw = switch(4, 0);
    sw.on_pointer_multi(PointerEvent::Down { x: 100.0, y: 16.0 });
    assert_eq!(sw.on_key_multi(End), Some(3));
    let outside = PointerEvent::Up { x: 100.0, y: 500.0 };
    assert_eq!(sw.on_pointer_multi(outside), Some(3));
}
