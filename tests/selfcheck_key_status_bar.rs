use vitrum::KeyCode;
use vitrum::components::{GlassStatusBar, PointerEvent, StatusSlot, UiRect};

use StatusSlot::{Center as C, Left as L, Right as R};

fn bar(width: f32, slots: &[StatusSlot]) -> GlassStatusBar {
    let mut bar = GlassStatusBar::new(UiRect::new(0.0, 0.0, width, 32.0));
    for &slot in slots {
        bar.push_pill(slot, 60.0);
    }
    bar
}

/// Pushed out of order; on screen: 1, 3, 2, 0, 4.
fn mixed() -> GlassStatusBar {
    bar(600.0, &[R, L, C, L, R])
}

const ORDER: [usize; 5] = [1, 3, 2, 0, 4];
const OTHER_KEYS: [KeyCode; 9] = [
    KeyCode::Up,
    KeyCode::Down,
    KeyCode::Escape,
    KeyCode::Tab,
    KeyCode::Char('a'),
    KeyCode::Backspace,
    KeyCode::PageUp,
    KeyCode::PageDown,
    KeyCode::Delete,
];

fn settle(bar: &mut GlassStatusBar) {
    for _ in 0..600 {
        bar.step(1.0 / 60.0);
    }
}

/// The hovered index and the whole lens state.
fn snapshot(bar: &GlassStatusBar) -> (Option<usize>, String) {
    (bar.hovered(), format!("{:?}", bar.lenses()))
}

fn pointer_on(bar: &mut GlassStatusBar, index: usize) {
    for x in 0..600 {
        bar.on_pointer(PointerEvent::Move {
            x: x as f32,
            y: 16.0,
        });
        if bar.hovered() == Some(index) {
            return;
        }
    }
    panic!("pill {index} not found");
}

#[test]
fn arrows_walk_the_screen_order_and_wrap() {
    for (key, mut expected) in [(KeyCode::Right, ORDER), (KeyCode::Left, ORDER)] {
        if key == KeyCode::Left {
            expected.reverse();
        }
        let mut bar = mixed();
        let mut last_x = None;
        for step in 0..expected.len() * 2 {
            assert_eq!(bar.on_key(key), None);
            assert_eq!(bar.hovered(), Some(expected[step % 5]), "{key:?} {step}");
            settle(&mut bar);
            let lenses = bar.lenses();
            assert_eq!(lenses.len(), 1);
            if let Some(x) = last_x.filter(|_| step % 5 != 0) {
                assert_eq!(lenses[0].x > x, key == KeyCode::Right);
            }
            last_x = Some(lenses[0].x);
        }
    }
}

#[test]
fn every_slot_layout_is_walked_left_to_right() {
    let mut cases = 0;
    for len in 1..=4_u32 {
        for mut code in 0..3_usize.pow(len) {
            let slots: Vec<_> = (0..len)
                .map(|_| {
                    let slot = [L, C, R][code % 3];
                    code /= 3;
                    slot
                })
                .collect();
            let mut b = bar(1000.0, &slots);
            let xs: Vec<f32> = (0..len)
                .map(|_| {
                    b.on_key(KeyCode::Right);
                    settle(&mut b);
                    b.lenses()[0].x
                })
                .collect();
            assert!(xs.is_sorted_by(|a, b| a < b), "{slots:?}: {xs:?}");
            cases += 1;
        }
    }
    assert_eq!(cases, 120);
}

#[test]
fn home_and_end_go_to_the_ends_from_anywhere() {
    for start in [None, Some(0), Some(1), Some(2), Some(3), Some(4)] {
        for (key, expected) in [(KeyCode::Home, 1), (KeyCode::End, 4)] {
            let mut bar = mixed();
            if let Some(i) = start {
                pointer_on(&mut bar, i);
            }
            assert_eq!(bar.on_key(key), None);
            assert_eq!(bar.hovered(), Some(expected), "{key:?} from {start:?}");
        }
    }
}

#[test]
fn activation_matches_a_pointer_click() {
    for key in [KeyCode::Enter, KeyCode::Space] {
        for index in ORDER {
            let (mut keyed, mut clicked) = (mixed(), mixed());
            pointer_on(&mut keyed, index);
            pointer_on(&mut clicked, index);
            let x = (0..600)
                .map(|x| x as f32)
                .find(|&x| {
                    clicked.on_pointer(PointerEvent::Move { x, y: 16.0 });
                    clicked.hovered() == Some(index)
                })
                .unwrap();
            assert_eq!(
                keyed.on_key(key),
                clicked.on_pointer(PointerEvent::Down { x, y: 16.0 })
            );
            keyed.step(0.05);
            clicked.step(0.05);
            assert_eq!(snapshot(&keyed), snapshot(&clicked));
        }
        let mut bar = mixed();
        assert_eq!(bar.on_key(key), None);
        pointer_on(&mut bar, 2);
        bar.on_pointer(PointerEvent::Leave);
        assert_eq!(bar.on_key(key), None);
    }
}

#[test]
fn keys_continue_from_the_pointer() {
    let mut bar = mixed();
    pointer_on(&mut bar, 2);
    bar.on_key(KeyCode::Right);
    assert_eq!(bar.on_key(KeyCode::Enter), Some(0));
    pointer_on(&mut bar, 3);
    bar.on_key(KeyCode::Left);
    assert_eq!(bar.on_key(KeyCode::Space), Some(1));
    bar.on_pointer(PointerEvent::Leave);
    bar.on_key(KeyCode::Left);
    assert_eq!(bar.hovered(), Some(4));
}

#[test]
fn keys_with_nothing_to_do_change_nothing() {
    let mut cases: Vec<(GlassStatusBar, KeyCode)> = Vec::new();
    for key in OTHER_KEYS {
        let mut hovered = mixed();
        pointer_on(&mut hovered, 2);
        cases.push((hovered, key));
        cases.push((mixed(), key));
    }
    for (slots, start, key) in [
        (&[L, C][..], 0, KeyCode::Home),
        (&[L, C], 1, KeyCode::End),
        (&[C], 0, KeyCode::Left),
        (&[C], 0, KeyCode::Right),
    ] {
        let mut b = bar(600.0, slots);
        pointer_on(&mut b, start);
        cases.push((b, key));
    }
    for (mut bar, key) in cases {
        settle(&mut bar);
        let before = snapshot(&bar);
        assert_eq!(bar.on_key(key), None, "{key:?}");
        assert!(!bar.step(1.0 / 60.0), "{key:?}");
        assert_eq!(snapshot(&bar), before, "{key:?}");
    }
}

#[test]
fn empty_narrow_and_growing_bars_never_panic() {
    let keys = [
        KeyCode::Left,
        KeyCode::Right,
        KeyCode::Home,
        KeyCode::End,
        KeyCode::Enter,
        KeyCode::Space,
    ];
    for width in [0.0, 30.0, 600.0, f32::NAN] {
        let mut b = bar(width, &[]);
        for key in keys.into_iter().chain(OTHER_KEYS) {
            assert_eq!(b.on_key(key), None);
            assert_eq!(b.hovered(), None);
        }
        for slot in [R, C, L, R, C, L] {
            b.push_pill(slot, 200.0);
            for key in keys.into_iter().chain(OTHER_KEYS) {
                b.on_key(key);
                assert!(b.hovered().is_none_or(|i| i < 6));
            }
        }
        b.on_key(KeyCode::Home);
        assert_eq!(b.hovered(), Some(2));
    }
}
