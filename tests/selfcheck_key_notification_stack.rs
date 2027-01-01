//! Keyboard operation of the notification stack.

use vitrum::components::{GlassNotificationStack, NotificationId, PointerEvent};
use vitrum::{KeyCode, LensSpec};

const OTHER: [KeyCode; 9] = [
    KeyCode::Tab,
    KeyCode::Enter,
    KeyCode::Space,
    KeyCode::Left,
    KeyCode::Right,
    KeyCode::PageUp,
    KeyCode::PageDown,
    KeyCode::Backspace,
    KeyCode::Char('x'),
];
const MOVES: [KeyCode; 4] = [KeyCode::Up, KeyCode::Down, KeyCode::Home, KeyCode::End];

/// A settled stack of `n` cards; the ids come back top (newest) first.
fn stack(n: usize) -> (GlassNotificationStack, Vec<NotificationId>) {
    let mut s = GlassNotificationStack::new([0.0, 0.0], 300.0, 60.0, 4);
    let mut ids: Vec<_> = (0..n).map(|_| s.push(60.0)).collect();
    ids.reverse();
    run(&mut s, 2.0);
    (s, ids)
}

fn run(s: &mut GlassNotificationStack, secs: f32) {
    for _ in 0..(secs / 0.05) as usize {
        s.step(0.05);
    }
}

fn look(s: &GlassNotificationStack) -> Vec<(f32, f32)> {
    let f = |l: &LensSpec| (l.y, l.opacity);
    s.lenses().iter().map(f).collect()
}

fn click(s: &mut GlassNotificationStack, row: usize) -> Option<NotificationId> {
    let y = row as f32 * 70.0 + 30.0;
    s.on_pointer(PointerEvent::Down { x: 150.0, y })
}

#[test]
fn movement_wraps_and_changes_nothing_else() {
    use KeyCode::{Down, End, Home, Up};
    let cases: [(&[KeyCode], usize); 8] = [
        (&[Down], 0),
        (&[Up], 2),
        (&[Down, Down], 1),
        (&[Down, Down, Down, Down], 0),
        (&[Down, Up], 2),
        (&[Home], 0),
        (&[End], 2),
        (&[End, Home, End, Down], 0),
    ];
    for (keys, row) in cases {
        let (mut s, ids) = stack(3);
        let before = look(&s);
        for &key in keys {
            assert_eq!(s.on_key(key), None, "{keys:?}");
        }
        assert_eq!(s.highlighted(), Some(ids[row]), "{keys:?}");
        assert_eq!(look(&s), before, "{keys:?}");
        assert_eq!(s.len(), 3);
    }
    for key in MOVES {
        let (mut s, ids) = stack(1);
        for _ in 0..3 {
            s.on_key(key);
            assert_eq!(s.highlighted(), Some(ids[0]), "{key:?}");
        }
    }
}

#[test]
fn delete_and_escape_match_a_click_and_move_on() {
    for key in [KeyCode::Delete, KeyCode::Escape] {
        for row in 0..3 {
            let (mut s, ids) = stack(3);
            let mut twin = s.clone();
            for _ in 0..=row {
                s.on_key(KeyCode::Down);
            }
            assert_eq!(s.on_key(key), click(&mut twin, row), "{key:?} {row}");
            assert_eq!(s.highlighted(), Some(ids[(row + 1) % 3]));
            for _ in 0..40 {
                assert_eq!(s.step(0.05), twin.step(0.05));
                assert_eq!(look(&s), look(&twin), "{key:?} {row}");
            }
            assert_eq!(s.len(), 2);
            assert_eq!(s.highlighted(), Some(ids[(row + 1) % 3]));
        }
        // Repeated presses, with no frame between them, take each card once.
        let (mut s, ids) = stack(3);
        s.on_key(KeyCode::Home);
        for id in ids {
            assert_eq!(s.on_key(key), Some(id));
        }
        assert_eq!(s.highlighted(), None);
        assert_eq!(s.on_key(key), None);
    }
}

#[test]
fn fading_cards_are_skipped() {
    let (mut s, ids) = stack(3);
    s.dismiss(ids[1]);
    s.on_key(KeyCode::Down);
    s.on_key(KeyCode::Down);
    assert_eq!(s.highlighted(), Some(ids[2]));
    s.on_key(KeyCode::Up);
    assert_eq!(s.highlighted(), Some(ids[0]));
}

#[test]
fn a_gone_card_is_never_highlighted() {
    type Lose = fn(&mut GlassNotificationStack, NotificationId);
    let lose: [(&str, Lose); 4] = [
        ("dismiss", |s, id| {
            s.dismiss(id);
        }),
        ("click", |s, _| {
            click(s, 3);
        }),
        ("evict", |s, _| {
            s.push(60.0);
        }),
        ("expire", |s, _| run(s, 61.0)),
    ];
    for (name, lose) in lose {
        // The bottom card is the oldest, so a full stack evicts it first.
        let (mut s, ids) = stack(4);
        s.on_key(KeyCode::End);
        lose(&mut s, ids[3]);
        assert_eq!(s.highlighted(), None, "{name}");
        assert_eq!(s.on_key(KeyCode::Delete), None, "{name}");
        run(&mut s, 2.0);
        assert_eq!(s.highlighted(), None, "{name}");
        s.on_key(KeyCode::Down);
        let top = s.clone().on_key(KeyCode::Delete);
        assert_eq!(s.highlighted(), top, "{name}");
        assert_eq!(top.is_some(), !s.is_empty(), "{name}");
    }
}

#[test]
fn highlight_follows_its_card_when_rows_shift() {
    let (mut s, ids) = stack(3);
    s.on_key(KeyCode::Down);
    s.on_key(KeyCode::Down);
    let newest = s.push(60.0);
    assert_eq!(s.highlighted(), Some(ids[1]));
    s.dismiss(newest);
    s.dismiss(ids[0]);
    run(&mut s, 2.0);
    assert_eq!(s.highlighted(), Some(ids[1]));
    assert_eq!(s.on_key(KeyCode::Delete), Some(ids[1]));
}

#[test]
fn keys_without_an_effect_change_nothing() {
    for n in [0, 3] {
        for highlight in [false, true] {
            let (mut s, _) = stack(n);
            if highlight {
                s.on_key(KeyCode::End);
            }
            let (before, at) = (look(&s), s.highlighted());
            let mut keys = OTHER.to_vec();
            if !highlight {
                keys.extend([KeyCode::Delete, KeyCode::Escape]);
            }
            for key in keys {
                assert_eq!(s.on_key(key), None, "{key:?}");
                assert_eq!(s.highlighted(), at, "{key:?}");
                assert_eq!(look(&s), before, "{key:?}");
            }
        }
    }
}

#[test]
fn an_empty_stack_ignores_every_key() {
    let (mut s, _) = stack(0);
    for key in MOVES.into_iter().chain([KeyCode::Delete, KeyCode::Escape]) {
        assert_eq!(s.on_key(key), None);
        assert_eq!(s.highlighted(), None);
    }
}
