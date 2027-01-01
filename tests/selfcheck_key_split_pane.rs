//! Keyboard operation of `GlassSplitPane`.

use vitrum::KeyCode;
use vitrum::components::{GlassSplitPane, PointerEvent, UiRect};

const STEPS: [(KeyCode, f32); 6] = [
    (KeyCode::Right, 0.01),
    (KeyCode::Left, -0.01),
    (KeyCode::PageUp, 0.1),
    (KeyCode::PageDown, -0.1),
    (KeyCode::Home, -1.0),
    (KeyCode::End, 1.0),
];

const UNUSED: [KeyCode; 9] = [
    KeyCode::Up,
    KeyCode::Down,
    KeyCode::Enter,
    KeyCode::Space,
    KeyCode::Escape,
    KeyCode::Tab,
    KeyCode::Delete,
    KeyCode::Backspace,
    KeyCode::Char('a'),
];

fn pane(width: f32, ratio: f32) -> GlassSplitPane {
    GlassSplitPane::new(UiRect::new(20.0, 10.0, width, 500.0), ratio)
}

fn ratio(p: &GlassSplitPane) -> f32 {
    let (left, right) = p.panes();
    left.width / (left.width + right.width)
}

fn settle(p: &mut GlassSplitPane) {
    for _ in 0..600 {
        p.step(1.0 / 60.0);
    }
}

#[test]
fn each_key_moves_like_a_drag_and_stops_at_the_limits() {
    for start in [0.15_f32, 0.155, 0.5, 0.845, 0.85] {
        for (key, delta) in STEPS {
            let what = format!("{key:?} from {start}");
            let want = (start + delta).clamp(0.15, 0.85);
            let mut p = pane(1000.0, start);
            let got = p.on_key(key);
            assert!((ratio(&p) - want).abs() < 1e-5, "{what}: {}", ratio(&p));
            assert_eq!(got.is_some(), (want - start).abs() > 1e-4, "{what}");

            let mut dragged = pane(1000.0, start);
            dragged.on_pointer(PointerEvent::Down {
                x: 20.0 + 1000.0 * start,
                y: 200.0,
            });
            let by_pointer = dragged.on_pointer(PointerEvent::Move {
                x: 20.0 + 1000.0 * want,
                y: 200.0,
            });
            assert_eq!(got.is_some(), by_pointer.is_some(), "{what}");
            if let (Some(a), Some(b)) = (got, by_pointer) {
                assert!((a - b).abs() < 1e-4, "{what}: {a} {b}");
                assert!((a - ratio(&p)).abs() < 1e-5, "{what}");
            }
        }
    }
}

#[test]
fn walking_to_a_limit_lands_exactly_on_it() {
    for (key, from, limit) in [
        (KeyCode::Right, 0.15, 0.85_f32),
        (KeyCode::Left, 0.85, 0.15),
        (KeyCode::PageUp, 0.15, 0.85),
        (KeyCode::PageDown, 0.85, 0.15),
    ] {
        let mut p = pane(1000.0, from);
        let mut last = from;
        for _ in 0..100 {
            last = p.on_key(key).unwrap_or(last);
        }
        assert_eq!(last.to_bits(), limit.to_bits(), "{key:?}: {last}");
        assert_eq!(p.on_key(key), None, "{key:?}");
        assert_eq!(p.panes(), pane(1000.0, limit).panes(), "{key:?}");
    }
}

#[test]
fn other_keys_and_unusable_panes_change_nothing() {
    for key in UNUSED {
        let mut p = pane(1000.0, 0.5);
        assert_eq!(p.on_key(key), None, "{key:?}");
        assert_eq!(p.panes(), pane(1000.0, 0.5).panes(), "{key:?}");
    }
    for width in [0.0, -100.0, f32::NAN] {
        for (key, _) in STEPS {
            let mut p = pane(width, 0.5);
            assert_eq!(p.on_key(key), None, "{key:?} width {width}");
        }
    }
}

#[test]
fn keys_leave_the_handle_and_the_drag_alone() {
    let at = |x| PointerEvent::Move { x, y: 200.0 };
    let down = PointerEvent::Down { x: 520.0, y: 200.0 };
    for events in [vec![], vec![at(520.0)], vec![down]] {
        for key in STEPS.map(|s| s.0).into_iter().chain(UNUSED) {
            let what = format!("{key:?} after {events:?}");
            let mut p = pane(1000.0, 0.5);
            let mut twin = p.clone();
            for &e in &events {
                p.on_pointer(e);
                twin.on_pointer(e);
            }
            settle(&mut p);
            settle(&mut twin);
            p.on_key(key);
            settle(&mut p);
            let opacity = |p: &GlassSplitPane| p.handle_lens().map(|l| (l.opacity, l.width));
            assert_eq!(opacity(&p), opacity(&twin), "{what}");
            // Only a pane that was dragging before the key follows the next move.
            let dragging = events == [down];
            assert_eq!(p.on_pointer(at(720.0)).is_some(), dragging, "{what}");
        }
    }
}
