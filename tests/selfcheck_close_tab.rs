//! Closing a tab must leave the selected tab selected.

use vitrum::KeyCode;
use vitrum::components::{GlassTabStrip, PointerEvent, TabStripEvent, UiRect};

const MAX_W: f32 = 160.0;
const BOUNDS: UiRect = UiRect {
    x: 10.0,
    y: 20.0,
    width: 600.0,
    height: 36.0,
};

/// Width of one tab slot: capped, or squeezed to leave room for the add button.
fn slot(count: usize) -> f32 {
    ((BOUNDS.width - 36.0 - 8.0) / count as f32).min(MAX_W)
}

fn click(s: &mut GlassTabStrip, dx: f32) -> Option<TabStripEvent> {
    s.on_pointer(PointerEvent::Down {
        x: BOUNDS.x + dx,
        y: BOUNDS.y + 18.0,
    })
}

fn strip(count: usize, active: usize) -> GlassTabStrip {
    let mut s = GlassTabStrip::new(BOUNDS, count, MAX_W);
    click(&mut s, slot(count) * active as f32 + 20.0);
    assert_eq!(s.state(), (count, active));
    settle(&mut s);
    s
}

fn settle(s: &mut GlassTabStrip) {
    for _ in 0..2000 {
        if !s.step(1.0 / 120.0) {
            return;
        }
    }
    panic!("lens never settled");
}

fn lens(s: &GlassTabStrip) -> [f32; 4] {
    let l = s.active_lens();
    [l.x, l.y, l.width, l.height]
}

/// Expected state from tab identities: the selected tab keeps its identity, and
/// when it is the one closed, its position goes to whatever now sits there.
fn model(count: usize, active: usize, closed: usize) -> (usize, usize) {
    if count <= 1 || closed >= count {
        return (count, active);
    }
    let mut ids: Vec<usize> = (0..count).collect();
    ids.remove(closed);
    let index = ids
        .iter()
        .position(|&id| id == active)
        .unwrap_or(active.min(ids.len() - 1));
    (ids.len(), index)
}

fn assert_lands(s: &mut GlassTabStrip, case: &str) {
    let (count, active) = s.state();
    assert!(active < count, "{case}");
    settle(s);
    let want = lens(&strip(count, active));
    for (got, want) in lens(s).into_iter().zip(want) {
        assert!((got - want).abs() < 0.5, "{case}: {got} != {want}");
    }
}

#[test]
fn close_tab_keeps_the_selected_tab() {
    for count in 1..=6 {
        for active in 0..count {
            for closed in (0..=count).chain([usize::MAX]) {
                let case = format!("count {count} active {active} closed {closed}");
                let mut s = strip(count, active);
                let before = lens(&s);
                let changed = count > 1 && closed < count;
                assert_eq!(s.close_tab(closed), changed, "{case}");
                assert_eq!(s.state(), model(count, active, closed), "{case}");
                // The lens glides: nothing moves until the next step.
                assert_eq!(lens(&s), before, "{case}");
                if !changed {
                    assert!(!s.step(1.0 / 120.0), "{case}");
                }
                assert_lands(&mut s, &case);
            }
        }
    }
}

#[test]
fn close_zone_and_delete_key_go_the_same_way() {
    for count in 2..=6 {
        for active in 0..count {
            for closed in 0..count {
                let case = format!("count {count} active {active} closed {closed}");
                let mut s = strip(count, active);
                let zone = slot(count) * (closed + 1) as f32 - 10.0;
                assert_eq!(
                    click(&mut s, zone),
                    Some(TabStripEvent::Closed(closed)),
                    "{case}"
                );
                assert_eq!(s.state(), model(count, active, closed), "{case}");
                assert_lands(&mut s, &case);
            }
            let mut s = strip(count, active);
            assert_eq!(
                s.on_key(KeyCode::Delete),
                Some(TabStripEvent::Closed(active))
            );
            assert_eq!(s.state(), model(count, active, active));
            assert_lands(&mut s, "delete");
        }
    }
}

#[test]
fn repeated_closes_before_the_selection_follow_it() {
    let mut s = strip(6, 5);
    for left in (1..6).rev() {
        assert!(s.close_tab(0));
        assert_eq!(s.state(), (left, left - 1));
        assert_lands(&mut s, "repeat");
    }
    assert!(!s.close_tab(0));
    assert_eq!(s.state(), (1, 0));
}

#[test]
fn mixed_operations_while_the_lens_glides_keep_the_selected_tab() {
    let mut seed = 1u32;
    let mut roll = |n: usize| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 16) as usize % n
    };
    let mut closed_before_selection = 0;
    for run in 0..200 {
        let count = 1 + roll(6);
        let mut s = GlassTabStrip::new(BOUNDS, count, MAX_W);
        // Tab identities and the selected one, kept beside the strip.
        let mut ids: Vec<usize> = (0..count).collect();
        let mut selected = 0;
        let mut next_id = count;
        for op in 0..40 {
            let case = format!("run {run} op {op}");
            match roll(4) {
                0 if ids.len() < 9 => {
                    s.add_tab();
                    ids.push(next_id);
                    selected = next_id;
                    next_id += 1;
                }
                1 => {
                    s.on_key(KeyCode::Left);
                    let at = ids.iter().position(|&id| id == selected).unwrap();
                    selected = ids[(at + ids.len() - 1) % ids.len()];
                }
                _ => {
                    let index = roll(ids.len() + 1);
                    let at = ids.iter().position(|&id| id == selected).unwrap();
                    let changed = ids.len() > 1 && index < ids.len();
                    assert_eq!(s.close_tab(index), changed, "{case}");
                    if changed {
                        closed_before_selection += usize::from(index < at);
                        ids.remove(index);
                        if index == at {
                            selected = ids[at.min(ids.len() - 1)];
                        }
                    }
                }
            }
            let at = ids.iter().position(|&id| id == selected).unwrap();
            assert_eq!(s.state(), (ids.len(), at), "{case}");
            s.step(1.0 / 120.0);
        }
        assert_lands(&mut s, &format!("run {run}"));
    }
    assert!(closed_before_selection > 100, "{closed_before_selection}");
}
