//! A compact rail held open by the pointer reads as expanded, but offers neither
//! `Expand` nor `Collapse`: no key would carry either out.

use vitrum::accesskit::{Action, Node};
use vitrum::components::PointerEvent;
use vitrum::components::sidebar::{GlassSidebar, SidebarMode};
use vitrum::{Accessible, KeyCode};

fn sidebar(mode: SidebarMode) -> GlassSidebar {
    let mut side = GlassSidebar::new(10.0, 20.0, 400.0, 48.0, 220.0);
    side.set_mode(mode);
    side
}

fn at(x: f32, y: f32) -> PointerEvent {
    PointerEvent::Move { x, y }
}

fn hovered() -> GlassSidebar {
    let mut side = sidebar(SidebarMode::Compact);
    side.on_pointer(at(20.0, 30.0));
    side
}

/// The offered ones of `Expand` and `Collapse`.
fn offered(node: &Node) -> Vec<Action> {
    [Action::Expand, Action::Collapse]
        .into_iter()
        .filter(|&action| node.supports_action(action))
        .collect()
}

/// What is read and offered, and that each offered action is carried out by its key.
fn check(side: &GlassSidebar, case: &str) {
    let node = side.access_node("N");
    if side.mode() == SidebarMode::Hidden {
        assert!(node.is_hidden(), "{case}");
        assert_eq!(node.is_expanded(), None, "{case}");
        assert!(offered(&node).is_empty(), "{case}");
        return;
    }
    let open = side.mode() == SidebarMode::Expanded || side.is_hover_expanded();
    assert!(!node.is_hidden(), "{case}");
    assert_eq!(node.is_expanded(), Some(open), "{case}");
    assert!(node.supports_action(Action::Click), "{case}");
    assert!(node.supports_action(Action::Focus), "{case}");
    let wanted: &[Action] = match (side.is_hover_expanded(), open) {
        (true, _) => &[],
        (false, true) => &[Action::Collapse],
        (false, false) => &[Action::Expand],
    };
    assert_eq!(offered(&node), wanted, "{case}");
    for action in offered(&node) {
        let mut after = side.clone();
        let (key, open) = match action {
            Action::Expand => (KeyCode::Right, true),
            _ => (KeyCode::Left, false),
        };
        after.on_key(key);
        assert_eq!(
            after.access_node("N").is_expanded(),
            Some(open),
            "{case}: {action:?}"
        );
    }
}

#[test]
fn a_rail_held_open_offers_neither_action() {
    // The rail starts at (10, 20) and is 48 wide, 220 once held open.
    let far = [(228.0, 30.0), (20.0, 418.0), (20.0, 30.0)];
    for (x, y) in [(10.0, 20.0), (20.0, 30.0), (56.0, 418.0)] {
        let mut side = sidebar(SidebarMode::Compact);
        side.on_pointer(at(x, y));
        for (fx, fy) in far {
            side.on_pointer(at(fx, fy));
            side.set_mode(SidebarMode::Compact);
            let case = format!("from ({x}, {y}) at ({fx}, {fy})");
            assert!(side.is_hover_expanded(), "{case}");
            check(&side, &case);
        }
    }
}

#[test]
fn every_other_state_offers_the_one_matching_action() {
    type Step = fn(&mut GlassSidebar);
    let steps: [(&str, Step); 9] = [
        ("leave", |s| s.on_pointer(PointerEvent::Leave)),
        ("move outside", |s| s.on_pointer(at(500.0, 30.0))),
        ("toggle", |s| s.toggle()),
        ("left", |s| s.on_key(KeyCode::Left)),
        ("right", |s| s.on_key(KeyCode::Right)),
        ("enter", |s| s.on_key(KeyCode::Enter)),
        ("expanded", |s| s.set_mode(SidebarMode::Expanded)),
        ("hidden", |s| s.set_mode(SidebarMode::Hidden)),
        ("compact", |s| s.set_mode(SidebarMode::Compact)),
    ];
    for mode in [
        SidebarMode::Hidden,
        SidebarMode::Compact,
        SidebarMode::Expanded,
    ] {
        let mut side = sidebar(mode);
        check(&side, &format!("{mode:?}"));
        side.on_pointer(at(20.0, 30.0));
        check(&side, &format!("{mode:?} under the pointer"));
    }
    for (name, step) in steps {
        let mut side = hovered();
        step(&mut side);
        check(&side, name);
    }
}

#[test]
fn no_mix_of_keys_pointer_and_mode_offers_a_dead_action() {
    let mut seed = 1_u64;
    let mut roll = move |sides: u64| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        (seed >> 33) % sides
    };
    let mut side = sidebar(SidebarMode::Compact);
    let mut held = 0;
    for step in 0..4000 {
        match roll(10) {
            0 => side.toggle(),
            1 => side.on_key(KeyCode::Left),
            2 => side.on_key(KeyCode::Right),
            3 => side.on_key(KeyCode::Space),
            4 => side.on_pointer(PointerEvent::Leave),
            5 => side.set_mode(SidebarMode::Compact),
            6 => side.set_mode(SidebarMode::Hidden),
            _ => side.on_pointer(at(roll(300) as f32, roll(500) as f32)),
        }
        check(&side, &format!("step {step}"));
        held += usize::from(side.is_hover_expanded());
    }
    assert!(held > 100, "{held}");
}

#[test]
fn a_held_rail_of_any_size_offers_neither_action_while_it_moves_and_under_odd_events() {
    let odd = [
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
        f32::MAX,
        -50.0,
        0.0,
        48.0,
    ];
    let mut cases = 0;
    for v in odd {
        for mode in [
            SidebarMode::Hidden,
            SidebarMode::Compact,
            SidebarMode::Expanded,
        ] {
            let mut side = GlassSidebar::new(v, v, v, v, v);
            side.set_mode(mode);
            let (x, y) = (
                if v.is_finite() { v } else { 0.0 },
                if v.is_finite() { v } else { 0.0 },
            );
            side.on_pointer(at(x, y));
            let held = side.is_hover_expanded();
            // At f32::MAX the rail's centre overflows to infinity, so no pointer can hit it.
            let reachable = mode == SidebarMode::Compact && v != f32::MAX;
            assert_eq!(held, reachable, "{v} {mode:?}");
            for event in [
                PointerEvent::Down { x, y },
                PointerEvent::Up { x, y },
                PointerEvent::Down { x: v, y: v },
                PointerEvent::Up { x: v, y: v },
            ] {
                side.on_pointer(event);
                assert_eq!(side.is_hover_expanded(), held, "{v} {mode:?} {event:?}");
                for frame in 0..5 {
                    check(&side, &format!("{v} {mode:?} {event:?} frame {frame}"));
                    side.step(0.05);
                    cases += 1;
                }
            }
            while side.step(0.05) {}
            check(&side, &format!("{v} {mode:?} settled"));
            side.on_pointer(at(v, v));
            check(&side, &format!("{v} {mode:?} moved to {v}"));
        }
    }
    assert_eq!(cases, 7 * 3 * 4 * 5);
}
