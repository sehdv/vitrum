#![allow(warnings, clippy::all)]
//! Keyboard use across the units: what a key can reach, what it shows, and the focus ring
//! after a dialog was closed by the pointer.

use std::collections::BTreeSet;
use vitrum::components::{
    GlassContextBar, GlassModal, GlassTabStrip, PointerEvent, TabStripEvent, UiRect,
};
use vitrum::{FocusManager, KeyCode, Modifiers};

const DT: f32 = 1.0 / 60.0;

/// Stands in for an insert key, should `KeyCode` get one: a real variant wins over this.
trait NoInsertKey {
    const Insert: KeyCode = KeyCode::Tab;
}
impl NoInsertKey for KeyCode {}

fn every_key() -> Vec<KeyCode> {
    use KeyCode::*;
    let mut keys = vec![
        Enter,
        Escape,
        Tab,
        Space,
        Up,
        Down,
        Left,
        Right,
        Backspace,
        Home,
        End,
        PageUp,
        PageDown,
        Delete,
        KeyCode::Insert,
    ];
    keys.extend((' '..='~').map(Char));
    keys
}

// ---- Tab strip: the pointer's three outcomes ----

fn strip(width: f32, count: usize, active: usize) -> GlassTabStrip {
    let mut s = GlassTabStrip::new(UiRect::new(10.0, 5.0, width, 36.0), count, 120.0);
    for _ in 0..active {
        s.on_key(KeyCode::Right);
    }
    assert_eq!(s.state(), (count, active));
    s
}

/// Every (strip before the key, strip after it, event) within two moves and then any key.
fn key_outcomes(from: &GlassTabStrip) -> Vec<(GlassTabStrip, GlassTabStrip, TabStripEvent)> {
    let moves = [KeyCode::Right, KeyCode::Left, KeyCode::Home, KeyCode::End];
    let mut starts = vec![from.clone()];
    for a in moves {
        let mut one = from.clone();
        one.on_key(a);
        starts.push(one.clone());
        for b in moves {
            let mut two = one.clone();
            two.on_key(b);
            starts.push(two);
        }
    }
    let mut out = Vec::new();
    for start in starts {
        for key in every_key() {
            let mut s = start.clone();
            if let Some(event) = s.on_key(key) {
                out.push((start.clone(), s, event));
            }
        }
    }
    out
}

/// Presses the `+` button where a pointer finds it, searching along the strip.
fn press_add(s: &mut GlassTabStrip, width: f32) -> bool {
    for px in 0..(width as i32 + 80) {
        let mut probe = s.clone();
        let down = PointerEvent::Down {
            x: 10.0 + px as f32,
            y: 23.0,
        };
        if probe.on_pointer(down) == Some(TabStripEvent::AddRequested) {
            *s = probe;
            return true;
        }
    }
    false
}

#[test]
fn a_key_can_ask_for_a_new_tab() {
    let mut clicked = strip(600.0, 3, 1);
    assert!(press_add(&mut clicked, 600.0), "the pointer can");
    let reached = key_outcomes(&strip(600.0, 3, 1))
        .iter()
        .any(|(_, _, e)| *e == TabStripEvent::AddRequested);
    assert!(
        reached,
        "no key gives AddRequested, which a click on + gives"
    );
}

#[test]
fn every_pointer_outcome_of_the_tab_strip_has_a_key() {
    let mut cases = 0;
    let mut missing = Vec::new();
    for width in [200.0, 600.0, 1600.0_f32] {
        for count in [1usize, 2, 3, 7] {
            for active in 0..count {
                let case = format!("width {width}, {active} of {count}");
                let s = strip(width, count, active);
                let mut clicked = s.clone();
                assert!(press_add(&mut clicked, width), "{case}: pointer");
                assert_eq!(
                    clicked.state(),
                    (count, active),
                    "{case}: pointer adds none"
                );

                let outcomes = key_outcomes(&s);
                let adds: Vec<_> = outcomes
                    .iter()
                    .filter(|o| o.2 == TabStripEvent::AddRequested)
                    .collect();
                if adds.is_empty() {
                    missing.push(case.clone());
                }
                for (before, after, _) in adds {
                    // Like the click: a request only, the application adds the tab.
                    assert_eq!(after.state(), before.state(), "{case}: request only");
                }
                let closes = outcomes
                    .iter()
                    .any(|o| matches!(o.2, TabStripEvent::Closed(_)));
                let selects = outcomes
                    .iter()
                    .any(|o| matches!(o.2, TabStripEvent::Selected(_)));
                assert_eq!((closes, selects), (count > 1, count > 1), "{case}");
                cases += 1;
            }
        }
    }
    assert_eq!(cases, 3 * 13);
    assert!(
        missing.is_empty(),
        "{} of {cases} strips cannot ask for a tab by key, first: {:?}",
        missing.len(),
        missing[0]
    );
}

#[test]
fn keeps_the_other_keys_of_the_tab_strip() {
    let mut cases = 0;
    for count in 1usize..6 {
        for active in 0..count {
            let moved = |to: usize| (to != active).then_some(TabStripEvent::Selected(to));
            for (key, want) in [
                (KeyCode::Right, moved((active + 1) % count)),
                (KeyCode::Left, moved((active + count - 1) % count)),
                (KeyCode::Home, moved(0)),
                (KeyCode::End, moved(count - 1)),
                (
                    KeyCode::Delete,
                    (count > 1).then_some(TabStripEvent::Closed(active)),
                ),
                // Tab belongs to the focus manager, Escape to the dialog around the strip.
                (KeyCode::Tab, None),
                (KeyCode::Escape, None),
                (KeyCode::PageUp, None),
                (KeyCode::Backspace, None),
                (KeyCode::Char('a'), None),
            ] {
                let got = strip(600.0, count, active).on_key(key);
                assert_eq!(got, want, "{key:?} on {active} of {count}");
                cases += 1;
            }
        }
    }
    assert_eq!(cases, 15 * 10);
}

// ---- Context bar: the action a key highlights ----

/// Whatever the bar may call its highlight: an own method wins over these.
trait NoHighlight {
    fn hovered(&self) {}
    fn hovered_action(&self) {}
    fn hover_lens(&self) {}
    fn highlighted(&self) {}
    fn highlighted_action(&self) {}
    fn highlight_lens(&self) {}
    fn action_lens(&self) {}
    fn lenses(&self) {}
}
impl NoHighlight for GlassContextBar {}

/// All an application can draw or read, with the animations at rest.
fn shown(bar: &GlassContextBar) -> String {
    let mut b = bar.clone();
    for _ in 0..240 {
        b.step(DT);
    }
    format!(
        "{:?} {:?} {:?} {:?} {:?} {:?} {:?} {:?} {:?}",
        b.bar_lens(),
        b.hovered(),
        b.hovered_action(),
        b.hover_lens(),
        b.highlighted(),
        b.highlighted_action(),
        b.highlight_lens(),
        b.action_lens(),
        b.lenses(),
    )
}

fn context_bar(actions: usize, width: f32) -> GlassContextBar {
    let mut bar = GlassContextBar::new(actions);
    bar.show_above(
        UiRect::new(300.0, 200.0, 60.0, 20.0),
        width,
        36.0,
        UiRect::new(0.0, 0.0, 900.0, 600.0),
    );
    bar
}

/// Left edge, top edge and width of a shown bar.
fn place(bar: &GlassContextBar) -> (f32, f32, f32) {
    let mut b = bar.clone();
    for _ in 0..240 {
        b.step(DT);
    }
    let l = b.bar_lens().expect("shown bar");
    (l.x, l.y, l.width)
}

#[test]
fn the_action_enter_would_run_can_be_seen() {
    let mut bar = context_bar(4, 200.0);
    bar.on_key(KeyCode::Right);
    let first = shown(&bar);
    bar.on_key(KeyCode::Right);
    let second = shown(&bar);
    assert_eq!(bar.clone().on_key(KeyCode::Enter), Some(1));
    assert_ne!(
        first, second,
        "the key moved from action 0 to 1 and nothing the bar offers changed"
    );
}

#[test]
fn every_highlight_of_the_context_bar_looks_different() {
    let mut cases = 0;
    let mut hidden = Vec::new();
    for actions in 1usize..=8 {
        for width in [60.0, 200.0, 480.0_f32] {
            let case = format!("{actions} actions, {width} px");
            let fresh = context_bar(actions, width);
            let (x, y, w) = place(&fresh);
            let mut looks = BTreeSet::from([shown(&fresh)]);
            let mut closed = BTreeSet::new();
            let mut bar = fresh.clone();
            for i in 0..actions {
                bar.on_key(KeyCode::Right);
                assert_eq!(bar.clone().on_key(KeyCode::Enter), Some(i), "{case}");
                looks.insert(shown(&bar));

                // The pointer on the same action gives the same picture.
                let mut pointed = fresh.clone();
                pointed.on_pointer(PointerEvent::Move {
                    x: x + w * (i as f32 + 0.5) / actions as f32,
                    y: y + 18.0,
                });
                assert_eq!(shown(&pointed), shown(&bar), "{case}, action {i}");

                // Nothing of it stays once the bar is closed.
                let mut gone = bar.clone();
                gone.on_key(KeyCode::Escape);
                closed.insert(shown(&gone));
            }
            assert_eq!(closed.len(), 1, "{case}: a closed bar shows a highlight");
            // One picture per action and one without any.
            if looks.len() != actions + 1 {
                hidden.push(format!("{case}: {} of {}", looks.len(), actions + 1));
            }
            cases += 1;
        }
    }
    assert_eq!(cases, 24);
    assert!(
        hidden.is_empty(),
        "{} bars hide the highlight, first: {} pictures",
        hidden.len(),
        hidden[0]
    );
}

// ---- Focus ring after a dialog was dismissed by the pointer ----

fn elements(n: u32) -> FocusManager {
    let mut m = FocusManager::new();
    for id in 1..=n {
        m.register(id, UiRect::new(100.0 * id as f32, 100.0, 40.0, 20.0), 4.0);
    }
    m
}

/// Left edge of the ring at rest.
fn ring_x(m: &mut FocusManager) -> Option<f32> {
    for _ in 0..240 {
        m.step(DT);
    }
    m.ring_lens().map(|l| l.x)
}

/// 3 px outside element `id`.
fn around(id: u32) -> Option<f32> {
    Some(100.0 * id as f32 - 3.0)
}

fn tab(m: &mut FocusManager) -> Option<u32> {
    m.on_key(Modifiers::NONE, KeyCode::Tab)
}

#[test]
fn no_ring_after_a_click_beside_the_dialog_closed_it() {
    let mut modal = GlassModal::new(UiRect::new(0.0, 0.0, 1000.0, 800.0), 300.0, 200.0, 20.0);
    let mut m = elements(1);
    m.register(2, UiRect::new(480.0, 390.0, 40.0, 20.0), 4.0);
    assert_eq!(tab(&mut m), Some(1));
    modal.set_open(true);
    m.push_trap(&[2]);
    assert!(ring_x(&mut m).is_some(), "keyboard use shows the ring");

    let click = PointerEvent::Down { x: 20.0, y: 700.0 };
    m.on_pointer(click);
    assert!(modal.on_pointer(click), "the click dismisses the dialog");
    m.pop_trap();

    assert_eq!(m.focused(), Some(1));
    assert_eq!(
        ring_x(&mut m),
        None,
        "the last input was the pointer, but the ring shows"
    );
}

#[test]
fn a_press_outside_any_depth_of_traps_leaves_no_ring_when_they_end() {
    let mut cases = 0;
    let mut bad = Vec::new();
    for depth in 1u32..=3 {
        for by_arrow in [false, true] {
            // Beside everything, on an element outside the trap, on the earlier element.
            for (x, y) in [(5.0, 700.0), (620.0, 110.0), (120.0, 110.0)] {
                let mut m = elements(6);
                let first = if by_arrow {
                    m.move_towards(KeyCode::Right)
                } else {
                    tab(&mut m)
                };
                assert_eq!(first, Some(1));
                for d in 1..=depth {
                    m.push_trap(&[d + 1]);
                }
                ring_x(&mut m);
                let case = format!("depth {depth}, arrow {by_arrow}, press at {x},{y}");
                for d in (1..=depth).rev() {
                    assert_eq!(m.focused(), Some(d + 1), "{case}");
                    assert_eq!(m.on_pointer(PointerEvent::Down { x, y }), None, "{case}");
                    // The press itself leaves the focus where it was.
                    assert_eq!(m.focused(), Some(d + 1), "{case}");
                    m.pop_trap();
                    assert_eq!(m.focused(), Some(d), "{case}");
                    if let Some(at) = ring_x(&mut m) {
                        bad.push(format!("{case}: ring at {at} after trap {d}"));
                    }
                }
                // The next key brings it back, at the newly focused element.
                assert_eq!(tab(&mut m), Some(2), "{case}");
                assert_eq!(ring_x(&mut m), around(2), "{case}");
                cases += 1;
            }
        }
    }
    assert_eq!(cases, 3 * 2 * 3);
    assert!(bad.is_empty(), "{} rings, first: {}", bad.len(), bad[0]);
}

#[test]
fn keeps_the_ring_when_the_keyboard_closes_the_dialog() {
    let mut cases = 0;
    for depth in 1u32..=3 {
        for key_after_press in [None, Some(KeyCode::Tab), Some(KeyCode::Right)] {
            let mut m = elements(6);
            tab(&mut m);
            for d in 1..=depth {
                m.push_trap(&[d + 1, 6]);
            }
            let case = format!("depth {depth}, {key_after_press:?}");
            if let Some(key) = key_after_press {
                m.on_pointer(PointerEvent::Down { x: 5.0, y: 700.0 });
                let moved = if key == KeyCode::Tab {
                    tab(&mut m)
                } else {
                    m.move_towards(key)
                };
                assert_eq!(moved, Some(6), "{case}");
                assert_eq!(ring_x(&mut m), around(6), "{case}");
            }
            for d in (1..=depth).rev() {
                m.pop_trap();
                assert_eq!(m.focused(), Some(d), "{case}");
                assert_eq!(ring_x(&mut m), around(d), "{case}");
            }
            cases += 1;
        }
    }
    assert_eq!(cases, 9);
    // A pointer user who never touched a key sees no ring in any dialog.
    let mut m = elements(3);
    m.on_pointer(PointerEvent::Down { x: 120.0, y: 110.0 });
    m.push_trap(&[2]);
    assert_eq!((m.focused(), ring_x(&mut m)), (Some(2), None));
    m.pop_trap();
    assert_eq!((m.focused(), ring_x(&mut m)), (Some(1), None));
}
