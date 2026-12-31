//! `GlassAccordion::is_expanded`: the state the control acts on, not the animated height.

use vitrum::KeyCode;
use vitrum::components::{GlassAccordion, PointerEvent};

const HEADER: f32 = 36.0;
const CONTENT: f32 = 80.0;

#[derive(Debug, Clone, Copy)]
enum Act {
    Toggle(usize),
    Key(KeyCode),
    Click(usize),
    Miss,
    Move,
    Step(f32),
}

fn acc(rows: usize, multiple: bool) -> GlassAccordion {
    GlassAccordion::new(
        0.0,
        0.0,
        260.0,
        6.0,
        multiple,
        &vec![(HEADER, CONTENT); rows],
    )
}

fn apply(a: &mut GlassAccordion, act: Act) {
    match act {
        Act::Toggle(i) => {
            let now = a.toggle(i);
            assert_eq!(a.is_expanded(i), now, "toggle({i})");
        }
        Act::Key(key) => {
            a.on_key(key);
        }
        Act::Click(i) => {
            let Some(&(_, header)) = a.section_rects().get(i) else {
                return;
            };
            let (x, y) = (
                header.x + header.width / 2.0,
                header.y + header.height / 2.0,
            );
            assert_eq!(a.on_pointer(PointerEvent::Down { x, y }), Some(i));
        }
        Act::Miss => {
            let (x, y) = (-100.0, -100.0);
            assert_eq!(a.on_pointer(PointerEvent::Down { x, y }), None);
        }
        Act::Move => {
            assert_eq!(a.on_pointer(PointerEvent::Move { x: 5.0, y: 5.0 }), None);
        }
        Act::Step(dt) => {
            a.step(dt);
        }
    }
}

fn states(a: &GlassAccordion, rows: usize) -> Vec<bool> {
    (0..rows)
        .map(|i| a.is_expanded(i).expect("row in range"))
        .collect()
}

/// The height every section settles at follows the state.
fn assert_heights_follow(mut a: GlassAccordion, rows: usize, name: &str) {
    for _ in 0..600 {
        a.step(1.0 / 60.0);
    }
    for (i, (full, _)) in a.section_rects().iter().enumerate().take(rows) {
        let open = a.is_expanded(i).expect("row in range");
        let want = if open { HEADER + CONTENT } else { HEADER };
        assert!((full.height - want).abs() < 0.5, "{name} row {i}");
    }
}

#[test]
fn state_after_each_sequence() {
    use Act::{Click, Key, Miss, Move, Step, Toggle};
    use KeyCode::{Down, End, Enter, Escape, Home, Space, Up};
    const O: bool = true;
    const C: bool = false;
    type Case<'a> = (&'a str, bool, &'a [Act], [bool; 3]);
    let cases: &[Case] = &[
        ("new", false, &[], [C, C, C]),
        ("toggle", false, &[Toggle(1)], [C, O, C]),
        ("toggle twice", false, &[Toggle(1), Toggle(1)], [C, C, C]),
        ("single replaces", false, &[Toggle(0), Toggle(2)], [C, C, O]),
        ("multiple keeps", true, &[Toggle(0), Toggle(2)], [O, C, O]),
        (
            "past the end",
            false,
            &[Toggle(1), Toggle(3), Toggle(usize::MAX)],
            [C, O, C],
        ),
        ("space", false, &[Key(Space)], [O, C, C]),
        ("enter on last", false, &[Key(End), Key(Enter)], [C, C, O]),
        (
            "moves only",
            false,
            &[
                Toggle(1),
                Key(Up),
                Key(Down),
                Key(Home),
                Key(End),
                Key(Escape),
            ],
            [C, O, C],
        ),
        ("click", false, &[Click(2)], [C, C, O]),
        ("click twice", true, &[Click(2), Click(2)], [C, C, C]),
        (
            "click single replaces",
            false,
            &[Click(0), Click(1)],
            [C, O, C],
        ),
        ("no hit", false, &[Toggle(0), Miss, Move], [O, C, C]),
        (
            "mid animation closing",
            false,
            &[Toggle(0), Step(1.0), Toggle(0), Step(0.001)],
            [C, C, C],
        ),
        (
            "hostile steps",
            true,
            &[
                Toggle(0),
                Step(f32::NAN),
                Step(f32::INFINITY),
                Step(-1.0),
                Step(0.0),
            ],
            [O, C, C],
        ),
    ];
    for &(name, multiple, acts, want) in cases {
        let mut a = acc(3, multiple);
        for &act in acts {
            apply(&mut a, act);
        }
        assert_eq!(states(&a, 3), want, "{name}");
        assert_heights_follow(a, 3, name);
    }
}

#[test]
fn state_is_set_before_the_height_moves() {
    let mut a = acc(1, false);
    a.toggle(0);
    assert_eq!(a.is_expanded(0), Some(true));
    assert!((a.section_rects()[0].0.height - HEADER).abs() < f32::EPSILON);
}

#[test]
fn none_past_the_end() {
    for rows in [0, 1, 3] {
        for multiple in [false, true] {
            let mut a = acc(rows, multiple);
            a.on_key(KeyCode::Space);
            for i in [rows, rows + 1, usize::MAX] {
                assert_eq!(a.is_expanded(i), None, "{rows} rows, index {i}");
            }
        }
    }
}
