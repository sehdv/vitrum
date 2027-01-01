//! Keyboard operation of `GlassDrawer`.

use vitrum::KeyCode;
use vitrum::components::{DrawerEdge, GlassDrawer, PointerEvent, UiRect};

const EDGES: [DrawerEdge; 4] = [
    DrawerEdge::Left,
    DrawerEdge::Right,
    DrawerEdge::Top,
    DrawerEdge::Bottom,
];

const OTHER_KEYS: [KeyCode; 14] = [
    KeyCode::Char('a'),
    KeyCode::Char('\u{1b}'),
    KeyCode::Enter,
    KeyCode::Tab,
    KeyCode::Space,
    KeyCode::Up,
    KeyCode::Down,
    KeyCode::Left,
    KeyCode::Right,
    KeyCode::Backspace,
    KeyCode::Home,
    KeyCode::End,
    KeyCode::PageUp,
    KeyCode::PageDown,
];

const DT: f32 = 1.0 / 60.0;

fn drawer(edge: DrawerEdge, size: f32, thickness: f32) -> GlassDrawer {
    GlassDrawer::new(UiRect::new(0.0, 0.0, size, size), edge, thickness)
}

fn open_for(edge: DrawerEdge, size: f32, thickness: f32, frames: usize) -> GlassDrawer {
    let mut d = drawer(edge, size, thickness);
    d.set_open(true);
    for _ in 0..frames {
        d.step(DT);
    }
    d
}

fn frame(d: &GlassDrawer) -> String {
    format!("{} {:?} {:?}", d.is_open(), d.current_rect(), d.lens_spec())
}

fn assert_same_animation(a: &mut GlassDrawer, b: &mut GlassDrawer, what: &str) {
    for i in 0..300 {
        assert_eq!(frame(a), frame(b), "{what} frame {i}");
        assert_eq!(a.step(DT), b.step(DT), "{what} frame {i}");
    }
}

#[test]
fn escape_matches_a_dismissing_click() {
    for edge in EDGES {
        for frames in [0, 1, 5, 600] {
            let what = format!("{edge:?} after {frames}");
            let mut keyed = open_for(edge, 1000.0, 260.0, frames);
            let mut clicked = keyed.clone();
            assert!(clicked.on_pointer(PointerEvent::Down { x: 500.0, y: 500.0 }));
            assert!(keyed.on_key(KeyCode::Escape), "{what}");
            assert!(!keyed.is_open(), "{what}");
            assert!(!keyed.on_key(KeyCode::Escape), "{what}");
            assert_same_animation(&mut keyed, &mut clicked, &what);
        }
    }
}

#[test]
fn escape_closes_where_no_outside_click_exists() {
    for edge in EDGES {
        // The drawer fills the viewport; `set_open(false)` is the oracle.
        for (size, thickness) in [(100.0, 500.0), (0.0, 260.0), (-50.0, f32::NAN)] {
            let what = format!("{edge:?} {size} {thickness}");
            let mut keyed = open_for(edge, size, thickness, 600);
            let mut closed = keyed.clone();
            closed.set_open(false);
            assert!(keyed.on_key(KeyCode::Escape), "{what}");
            assert_same_animation(&mut keyed, &mut closed, &what);
            keyed.set_open(true);
            assert!(keyed.on_key(KeyCode::Escape), "{what}");
        }
    }
}

#[test]
fn a_closed_drawer_and_other_keys_change_nothing() {
    for edge in EDGES {
        let shut = drawer(edge, 1000.0, 260.0);
        let mut closing = open_for(edge, 1000.0, 260.0, 600);
        closing.set_open(false);
        closing.step(DT);
        let mid = open_for(edge, 1000.0, 260.0, 3);

        let others = OTHER_KEYS.into_iter().chain([KeyCode::Delete]);
        for (name, start, keys) in [
            ("shut", &shut, others.clone().chain([KeyCode::Escape])),
            ("closing", &closing, others.clone().chain([KeyCode::Escape])),
            ("open", &mid, others.clone().chain([KeyCode::Char('q')])),
        ] {
            for key in keys {
                let what = format!("{edge:?} {name} {key:?}");
                let mut keyed = start.clone();
                let mut untouched = start.clone();
                assert!(!keyed.on_key(key), "{what}");
                assert_same_animation(&mut keyed, &mut untouched, &what);
            }
        }
    }
}

/// Every history of opening, closing and reopening, on odd geometry: Escape
/// answers like `set_open(false)` on an open drawer and does nothing otherwise.
#[test]
fn escape_after_any_history_matches_set_open_false() {
    let sizes = [1000.0, 40.0, 1.0, 0.0, -10.0, f32::NAN, f32::INFINITY];
    let thicknesses = [260.0, 0.0, -1.0, f32::NAN, f32::INFINITY];
    let histories: [&[(bool, usize)]; 7] = [
        &[],
        &[(true, 0)],
        &[(true, 600)],
        &[(true, 600), (false, 0)],
        &[(true, 600), (false, 2)],
        &[(true, 2), (false, 2), (true, 0)],
        &[(true, 600), (false, 600), (true, 3)],
    ];
    let mut cases = 0;
    for edge in EDGES {
        for size in sizes {
            for thickness in thicknesses {
                for history in histories {
                    let what = format!("{edge:?} {size} {thickness} {history:?}");
                    let mut keyed = drawer(edge, size, thickness);
                    for &(open, frames) in history {
                        keyed.set_open(open);
                        for _ in 0..frames {
                            keyed.step(DT);
                        }
                    }
                    let was_open = history.last().is_some_and(|h| h.0);
                    let mut oracle = keyed.clone();
                    if was_open {
                        oracle.set_open(false);
                    }
                    assert_eq!(keyed.on_key(KeyCode::Escape), was_open, "{what}");
                    assert_same_animation(&mut keyed, &mut oracle, &what);
                    cases += 1;
                }
            }
        }
    }
    assert_eq!(cases, 4 * 7 * 5 * 7);
}
