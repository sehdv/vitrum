//! Keyboard operation of `GlassChipGroup`.

use vitrum::KeyCode;
use vitrum::components::{GlassChipGroup, PointerEvent};

fn group(n: usize, multi: bool) -> GlassChipGroup {
    GlassChipGroup::new(0.0, 0.0, 30.0, 8.0, &vec![60.0; n], multi)
}

/// Centre of chip `i` in `group`.
fn click(i: usize) -> PointerEvent {
    PointerEvent::Down {
        x: 68.0 * i as f32 + 30.0,
        y: 15.0,
    }
}

/// Everything visible: selection and spring scale of the selected chips.
fn look(g: &GlassChipGroup) -> String {
    format!("{:?}", g.selected_lenses())
}

#[test]
fn arrows_home_and_end_only_move_the_highlight() {
    use KeyCode::{End, Home, Left, Right};
    let cases: [(usize, &[KeyCode], usize); 9] = [
        (3, &[Right], 1),
        (3, &[Right, Right], 2),
        (3, &[Right, Right, Right], 0),
        (3, &[Left], 2),
        (3, &[End], 2),
        (3, &[End, Home], 0),
        (1, &[Right], 0),
        (1, &[Left], 0),
        (1, &[End], 0),
    ];
    for (n, keys, want) in cases {
        let mut g = group(n, true);
        g.toggle(0);
        g.step(0.01);
        let before = look(&g);
        for &k in keys {
            assert_eq!(g.on_key(k), None, "{n} {keys:?}");
        }
        assert_eq!(g.highlighted(), want, "{n} {keys:?}");
        assert_eq!(look(&g), before, "{n} {keys:?}");
    }
}

#[test]
fn space_and_enter_match_a_pointer_click() {
    for multi in [false, true] {
        for key in [KeyCode::Space, KeyCode::Enter] {
            let mut keyed = group(3, multi);
            let mut clicked = group(3, multi);
            // Select 0, select 2, deselect 2, select 1.
            for i in [0, 2, 2, 1] {
                keyed.on_key(KeyCode::Home);
                for _ in 0..i {
                    keyed.on_key(KeyCode::Right);
                }
                let got = keyed.on_key(key);
                assert!(got.is_some());
                assert_eq!(got, clicked.on_pointer(click(i)), "{multi} {key:?} {i}");
                for _ in 0..3 {
                    assert_eq!(keyed.step(0.01), clicked.step(0.01));
                    assert_eq!(look(&keyed), look(&clicked), "{multi} {key:?} {i}");
                }
            }
        }
    }
}

#[test]
fn a_pointer_hit_or_toggle_moves_the_highlight() {
    let mut g = group(3, true);
    assert_eq!(g.on_pointer(click(2)), Some((2, true)));
    assert_eq!(g.highlighted(), 2);
    assert_eq!(g.on_key(KeyCode::Space), Some((2, false)));

    assert_eq!(g.toggle(1), Some(true));
    assert_eq!(g.highlighted(), 1);

    assert_eq!(g.toggle(3), None);
    assert_eq!(g.on_pointer(PointerEvent::Down { x: 900.0, y: 15.0 }), None);
    assert_eq!(g.on_pointer(PointerEvent::Move { x: 30.0, y: 15.0 }), None);
    assert_eq!(g.highlighted(), 1);
}

#[test]
fn other_keys_change_nothing() {
    use KeyCode::{Backspace, Char, Delete, Down, Escape, PageDown, PageUp, Tab, Up};
    let mut g = group(3, false);
    g.toggle(1);
    g.step(0.01);
    let before = format!("{g:?}");
    for k in [
        Up,
        Down,
        Tab,
        Escape,
        Backspace,
        PageUp,
        PageDown,
        Delete,
        Char(' '),
        Char('a'),
    ] {
        assert_eq!(g.on_key(k), None, "{k:?}");
        assert_eq!(format!("{g:?}"), before, "{k:?}");
    }
}

#[test]
fn an_empty_group_ignores_every_key() {
    use KeyCode::{End, Enter, Home, Left, Right, Space};
    for multi in [false, true] {
        let mut g = group(0, multi);
        for k in [Left, Right, Home, End, Space, Enter] {
            assert_eq!(g.on_key(k), None, "{k:?}");
            assert_eq!(g.highlighted(), 0);
        }
    }
}

#[derive(Debug, Clone, Copy)]
enum Op {
    Key(KeyCode),
    Click(usize),
    Toggle(usize),
}

/// Indices of the selected chips, read from where the lenses sit.
fn selected(g: &GlassChipGroup) -> Vec<usize> {
    g.selected_lenses()
        .iter()
        .map(|l| ((l.x + 0.5 * l.width - 30.0) / 68.0).round() as usize)
        .collect()
}

/// Every sequence of four operations against a plain model, and against a twin
/// that is only ever clicked and toggled.
#[test]
fn any_mix_of_keys_clicks_and_toggles_follows_the_model() {
    use KeyCode::{End, Enter, Home, Left, Right, Space, Tab};
    let mut ops: Vec<Op> = [Left, Right, Home, End, Space, Enter, Tab]
        .map(Op::Key)
        .to_vec();
    ops.extend((0..4).map(Op::Click));
    ops.extend((0..4).map(Op::Toggle));
    let len = ops.len();
    let mut runs = 0;
    for n in [0, 1, 2, 4] {
        for multi in [false, true] {
            for seq in 0..len.pow(4) {
                let seq: Vec<Op> = (0..4).map(|p| ops[seq / len.pow(p) % len]).collect();
                let mut g = group(n, multi);
                let mut twin = group(n, multi);
                let mut on = vec![false; n];
                let mut at = 0;
                for &op in &seq {
                    let hit = match op {
                        Op::Key(Space | Enter) => (n > 0).then_some(at),
                        Op::Key(key) => {
                            if n > 0 {
                                at = match key {
                                    Left => (at + n - 1) % n,
                                    Right => (at + 1) % n,
                                    Home => 0,
                                    End => n - 1,
                                    _ => at,
                                };
                            }
                            None
                        }
                        Op::Click(i) | Op::Toggle(i) => (i < n).then_some(i),
                    };
                    let want = hit.map(|i| {
                        let next = !on[i];
                        if next && !multi {
                            on.fill(false);
                        }
                        on[i] = next;
                        at = i;
                        (i, next)
                    });
                    match op {
                        Op::Key(key) => {
                            assert_eq!(g.on_key(key), want, "{n} {multi} {seq:?}");
                            if let Some((i, _)) = want {
                                assert_eq!(twin.on_pointer(click(i)), want, "{n} {multi} {seq:?}");
                            }
                        }
                        Op::Click(i) => {
                            assert_eq!(g.on_pointer(click(i)), want, "{n} {multi} {seq:?}");
                            assert_eq!(twin.on_pointer(click(i)), want, "{n} {multi} {seq:?}");
                        }
                        Op::Toggle(i) => {
                            let next = want.map(|w| w.1);
                            assert_eq!(g.toggle(i), next, "{n} {multi} {seq:?}");
                            assert_eq!(twin.toggle(i), next, "{n} {multi} {seq:?}");
                        }
                    }
                    assert_eq!(g.highlighted(), at, "{n} {multi} {seq:?}");
                    let want_on: Vec<usize> = (0..n).filter(|&i| on[i]).collect();
                    assert_eq!(selected(&g), want_on, "{n} {multi} {seq:?}");
                    assert_eq!(g.step(0.01), twin.step(0.01), "{n} {multi} {seq:?}");
                    assert_eq!(look(&g), look(&twin), "{n} {multi} {seq:?}");
                }
                runs += 1;
            }
        }
    }
    assert_eq!(runs, 4 * 2 * 15_usize.pow(4));
}

#[test]
fn a_long_row_wraps_at_both_ends() {
    let mut g = group(1000, false);
    assert_eq!(g.on_key(KeyCode::Left), None);
    assert_eq!(g.highlighted(), 999);
    assert_eq!(g.on_key(KeyCode::Space), Some((999, true)));
    assert_eq!(g.on_key(KeyCode::Right), None);
    assert_eq!(g.highlighted(), 0);
}
