//! Keyboard operation of `GlassPopover`: every key is compared with its pointer twin.

use vitrum::KeyCode;
use vitrum::components::{GlassPopover, PointerEvent};

const ROW: f32 = 32.0;
const COUNTS: [usize; 4] = [0, 1, 2, 7];
const IDLE: [KeyCode; 8] = [
    KeyCode::Left,
    KeyCode::Right,
    KeyCode::Tab,
    KeyCode::Char('a'),
    KeyCode::Backspace,
    KeyCode::Delete,
    KeyCode::PageUp,
    KeyCode::PageDown,
];

fn menu(count: usize) -> GlassPopover {
    GlassPopover::new(50.0, 50.0, 180.0, count, ROW)
}

fn centre(row: usize) -> (f32, f32) {
    (100.0, 50.0 + 6.0 + (row as f32 + 0.5) * ROW)
}

fn hover(menu: &mut GlassPopover, row: usize) {
    let (x, y) = centre(row);
    menu.on_pointer(PointerEvent::Move { x, y });
}

fn run(menu: &mut GlassPopover, frames: usize) {
    for _ in 0..frames {
        menu.step(1.0 / 60.0);
    }
}

fn state(menu: &GlassPopover) -> String {
    format!("{menu:?}")
}

/// Menus with no highlight and with each row highlighted, at rest and mid-flight.
fn starts(count: usize) -> Vec<(Option<usize>, GlassPopover)> {
    let rows = count.max(1);
    let mut left = menu(count);
    hover(&mut left, rows - 1);
    run(&mut left, 3);
    left.on_pointer(PointerEvent::Leave);
    let mut all = vec![(None, menu(count)), (None, left)];
    for row in 0..rows {
        for frames in [3, 120] {
            let mut m = menu(count);
            hover(&mut m, row);
            run(&mut m, frames);
            all.push((Some(row), m));
        }
    }
    all
}

#[test]
fn moves_match_a_pointer_move_to_the_row() {
    for count in COUNTS {
        let n = count.max(1);
        for (from, start) in starts(count) {
            let cases = [
                (KeyCode::Down, from.map_or(0, |i| (i + 1) % n)),
                (KeyCode::Up, from.map_or(n - 1, |i| (i + n - 1) % n)),
                (KeyCode::Home, 0),
                (KeyCode::End, n - 1),
            ];
            for (key, to) in cases {
                let mut keyed = start.clone();
                let mut pointed = start.clone();
                assert_eq!(
                    keyed.on_key(key),
                    None,
                    "{key:?} count {count} from {from:?}"
                );
                if from != Some(to) {
                    hover(&mut pointed, to);
                }
                assert_eq!(
                    keyed.hovered(),
                    Some(to),
                    "{key:?} count {count} from {from:?}"
                );
                for _ in 0..3 {
                    assert_eq!(state(&keyed), state(&pointed), "{key:?} count {count}");
                    run(&mut keyed, 5);
                    run(&mut pointed, 5);
                }
            }
        }
    }
}

#[test]
fn enter_and_space_click_the_highlighted_row() {
    for count in COUNTS {
        for (from, start) in starts(count) {
            for key in [KeyCode::Enter, KeyCode::Space] {
                let mut keyed = start.clone();
                let mut pointed = start.clone();
                let clicked = from.and_then(|row| {
                    let (x, y) = centre(row);
                    pointed.on_pointer(PointerEvent::Down { x, y })
                });
                assert_eq!(keyed.on_key(key), clicked);
                assert_eq!(clicked, from);
                assert_eq!(keyed.is_open(), from.is_none());
                assert_eq!(state(&keyed), state(&pointed), "{key:?} count {count}");
            }
        }
    }
}

#[test]
fn escape_matches_a_click_outside() {
    for count in COUNTS {
        for (_, start) in starts(count) {
            let mut keyed = start.clone();
            let mut pointed = start;
            pointed.on_pointer(PointerEvent::Down {
                x: -900.0,
                y: -900.0,
            });
            assert_eq!(keyed.on_key(KeyCode::Escape), None);
            assert!(!keyed.is_open());
            assert_eq!(keyed.hovered(), None);
            run(&mut keyed, 4);
            run(&mut pointed, 4);
            assert_eq!(state(&keyed), state(&pointed), "count {count}");
        }
    }
}

#[test]
fn other_keys_change_nothing() {
    for count in COUNTS {
        for (_, start) in starts(count) {
            for key in IDLE {
                let mut m = start.clone();
                assert_eq!(m.on_key(key), None);
                assert_eq!(state(&m), state(&start), "{key:?} count {count}");
            }
        }
    }
}

#[test]
fn a_closed_popover_ignores_every_key() {
    let mut by_click = menu(4);
    let (x, y) = centre(2);
    by_click.on_pointer(PointerEvent::Down { x, y });
    let mut by_enter = menu(4);
    by_enter.on_key(KeyCode::End);
    assert_eq!(by_enter.on_key(KeyCode::Enter), Some(3));
    let mut by_escape = menu(4);
    by_escape.on_key(KeyCode::Escape);

    let keys = [
        KeyCode::Up,
        KeyCode::Down,
        KeyCode::Home,
        KeyCode::End,
        KeyCode::Enter,
        KeyCode::Space,
        KeyCode::Escape,
    ];
    for closed in [by_click, by_enter, by_escape] {
        for key in keys.into_iter().chain(IDLE) {
            let mut m = closed.clone();
            assert_eq!(m.on_key(key), None, "{key:?}");
            assert_eq!(state(&m), state(&closed), "{key:?}");
        }
    }
}

#[test]
fn random_input_stays_in_range() {
    let keys = [
        KeyCode::Up,
        KeyCode::Down,
        KeyCode::Home,
        KeyCode::End,
        KeyCode::Enter,
        KeyCode::Space,
        KeyCode::Escape,
        KeyCode::Tab,
    ];
    let mut seed = 1_u32;
    let mut next = move |n: u32| {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (seed >> 16) % n
    };
    for size in [ROW, 0.0, -1.0, f32::NAN, f32::INFINITY] {
        for count in COUNTS {
            for _ in 0..50 {
                let mut m = GlassPopover::new(0.0, 0.0, size, count, size);
                for _ in 0..40 {
                    let got = match next(4) {
                        0 => m.on_pointer(PointerEvent::Move {
                            x: 20.0,
                            y: next(300) as f32,
                        }),
                        1 => m.on_pointer(PointerEvent::Leave),
                        _ => m.on_key(keys[next(8) as usize]),
                    };
                    m.step(1.0 / 60.0);
                    assert!(got.is_none_or(|row| row < count.max(1)));
                    assert!(m.hovered().is_none_or(|row| row < count.max(1)));
                }
            }
        }
    }
}
