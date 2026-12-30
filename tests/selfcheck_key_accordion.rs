//! Keyboard operation of `GlassAccordion`: a key toggle must act like a click on the header.

use vitrum::KeyCode::{self, *};
use vitrum::components::{GlassAccordion, PointerEvent, UiRect};

const OTHER_KEYS: [KeyCode; 11] = [
    Tab,
    Escape,
    Left,
    Right,
    PageUp,
    PageDown,
    Delete,
    Backspace,
    Char('a'),
    Char(' '),
    Char('1'),
];

fn acc(rows: usize, multiple: bool) -> GlassAccordion {
    let specs: Vec<(f32, f32)> = (0..rows).map(|i| (36.0, 50.0 + 10.0 * i as f32)).collect();
    GlassAccordion::new(10.0, 20.0, 260.0, 6.0, multiple, &specs)
}

fn click(a: &mut GlassAccordion, row: usize) -> Option<usize> {
    let header: UiRect = a.section_rects()[row].1;
    a.on_pointer(PointerEvent::Down {
        x: header.x + 20.0,
        y: header.y + header.height / 2.0,
    })
}

/// Settles both and checks that they look the same on every frame.
fn settle_together(a: &mut GlassAccordion, b: &mut GlassAccordion) {
    for _ in 0..120 {
        assert_eq!(a.section_rects(), b.section_rects());
        assert_eq!(a.step(1.0 / 60.0), b.step(1.0 / 60.0));
    }
}

#[test]
fn arrows_home_and_end_move_the_highlight_without_toggling() {
    let cases: [(usize, &[KeyCode], usize); 10] = [
        (4, &[Down], 1),
        (4, &[Down, Down, Up], 1),
        (4, &[Up], 3),
        (4, &[Up, Down], 0),
        (4, &[Down, Down, Down, Down], 0),
        (4, &[End], 3),
        (4, &[End, Home], 0),
        (4, &[Home], 0),
        (2, &[End, End, Down], 0),
        (1, &[Down, Up, End, Home], 0),
    ];
    for (rows, keys, expected) in cases {
        let mut a = acc(rows, false);
        let before = a.section_rects();
        assert_eq!(a.highlighted(), 0);
        for &key in keys {
            assert_eq!(a.on_key(key), None, "{rows} {keys:?}");
        }
        assert_eq!(a.highlighted(), expected, "{rows} {keys:?}");
        assert!(!a.step(1.0 / 60.0));
        assert_eq!(a.section_rects(), before);
    }
}

#[test]
fn space_and_enter_act_like_a_click_on_the_highlighted_header() {
    for multiple in [false, true] {
        for key in [Space, Enter] {
            let (mut keyed, mut clicked) = (acc(3, multiple), acc(3, multiple));
            // Open row 0, open row 2 (collapses row 0 in single mode), close row 2, close or reopen row 0.
            let steps: [(&[KeyCode], usize); 4] = [(&[], 0), (&[Up], 2), (&[], 2), (&[Home], 0)];
            for (moves, row) in steps {
                for &m in moves {
                    keyed.on_key(m);
                }
                assert_eq!(keyed.on_key(key), Some(row));
                assert_eq!(click(&mut clicked, row), Some(row));
                assert_eq!(keyed.highlighted(), row);
                settle_together(&mut keyed, &mut clicked);
            }
        }
    }
}

#[test]
fn highlight_follows_the_row_last_toggled_by_any_means() {
    let mut a = acc(4, true);
    a.on_key(Down);
    assert_eq!(click(&mut a, 2), Some(2));
    assert_eq!(a.highlighted(), 2);
    a.on_key(Down);
    assert_eq!(a.toggle(1), Some(true));
    assert_eq!(a.highlighted(), 1);
    a.on_key(End);
    assert_eq!(a.toggle(4), None);
    assert_eq!(
        a.on_pointer(PointerEvent::Down {
            x: -500.0,
            y: -500.0
        }),
        None
    );
    assert_eq!(a.highlighted(), 3);
    assert_eq!(a.on_key(Enter), Some(3));
}

#[test]
fn other_keys_change_nothing_even_mid_animation() {
    let mut a = acc(3, false);
    a.toggle(1);
    a.step(1.0 / 60.0);
    let mut twin = a.clone();
    for key in OTHER_KEYS {
        assert_eq!(a.on_key(key), None, "{key:?}");
        assert_eq!(a.highlighted(), 1, "{key:?}");
    }
    settle_together(&mut a, &mut twin);
}

#[test]
fn an_accordion_without_rows_ignores_every_key() {
    let mut a = acc(0, false);
    for key in [Up, Down, Home, End, Space, Enter]
        .into_iter()
        .chain(OTHER_KEYS)
    {
        assert_eq!(a.on_key(key), None, "{key:?}");
        assert_eq!(a.highlighted(), 0);
    }
}

/// Every sequence of up to three operations, on every row count, mode and odd geometry,
/// against a model of the spec and a twin that only ever uses the pointer.
#[test]
fn any_mix_of_keys_clicks_and_setters_matches_the_model() {
    let keys = [Up, Down, Home, End, Space, Enter, Tab, Escape];
    // 0..8 are keys, then a click on each of three rows, toggle(1), toggle(99), a missed click.
    let ops = keys.len() + 6;
    let geometries = [
        (36.0_f32, 80.0_f32, 6.0_f32),
        (0.0, 0.0, 0.0),
        (f32::NAN, -5.0, f32::INFINITY),
    ];
    let mut cases = 0;
    for (rows, multiple, (header, content, gap)) in [0_usize, 1, 2, 3]
        .into_iter()
        .flat_map(|r| [false, true].map(|m| (r, m)))
        .flat_map(|(r, m)| geometries.map(|g| (r, m, g)))
    {
        for code in 0..ops.pow(3) {
            let specs = vec![(header, content); rows];
            let mut a = GlassAccordion::new(0.0, 0.0, 0.0, gap, multiple, &specs);
            let mut b = a.clone();
            let (mut row, mut open) = (0_usize, vec![false; rows]);
            let mut rest = code;
            for n in 0..3 {
                let op = rest % ops;
                rest /= ops;
                let case = (rows, multiple, header, code, n, op);
                let mut pressed = None;
                if op < keys.len() {
                    let key = keys[op];
                    let got = a.on_key(key);
                    let mut expected = None;
                    if rows > 0 {
                        match key {
                            Up => row = (row + rows - 1) % rows,
                            Down => row = (row + 1) % rows,
                            Home => row = 0,
                            End => row = rows - 1,
                            Space | Enter => {
                                expected = Some(row);
                                pressed = Some(row);
                                assert_eq!(click(&mut b, row), Some(row), "{case:?}");
                            }
                            _ => {}
                        }
                    }
                    assert_eq!(got, expected, "{case:?}");
                } else if op < keys.len() + 3 {
                    let target = op - keys.len();
                    if target < rows {
                        pressed = Some(target);
                        assert_eq!(click(&mut a, target), Some(target), "{case:?}");
                        assert_eq!(click(&mut b, target), Some(target), "{case:?}");
                    }
                } else if op == keys.len() + 3 {
                    if rows > 1 {
                        pressed = Some(1);
                        assert!(a.toggle(1).is_some());
                        assert_eq!(click(&mut b, 1), Some(1), "{case:?}");
                    }
                } else if op == keys.len() + 4 {
                    assert_eq!(a.toggle(99), None);
                } else {
                    assert_eq!(
                        a.on_pointer(PointerEvent::Down {
                            x: -900.0,
                            y: -900.0
                        }),
                        None
                    );
                }
                if let Some(i) = pressed {
                    row = i;
                    let next = !open[i];
                    if next && !multiple {
                        open.fill(false);
                    }
                    open[i] = next;
                }
                assert_eq!(a.highlighted(), row, "{case:?}");
                a.step(1.0 / 60.0);
                b.step(1.0 / 60.0);
                assert_eq!(a.section_rects(), b.section_rects(), "{case:?}");
            }
            for _ in 0..240 {
                a.step(1.0 / 60.0);
            }
            // Open rows are the ones taller than their header, when they have content.
            if content > 0.0 {
                let seen: Vec<bool> = a
                    .section_rects()
                    .iter()
                    .map(|(full, head)| full.height > head.height + content / 2.0)
                    .collect();
                assert_eq!(seen, open, "{rows} {multiple} {code}");
            }
            cases += 1;
        }
    }
    assert_eq!(cases, 4 * 2 * 3 * 14_usize.pow(3));
}
