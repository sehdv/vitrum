//! The state `GlassChipGroup` reports to screen readers.

use vitrum::KeyCode;
use vitrum::components::{GlassChipGroup, PointerEvent};

fn group(n: usize, multi: bool) -> GlassChipGroup {
    GlassChipGroup::new(0.0, 0.0, 30.0, 8.0, &vec![60.0; n], multi)
}

/// A click in the middle of chip `i` of `group`.
fn click(i: u8) -> PointerEvent {
    PointerEvent::Down {
        x: 68.0 * f32::from(i) + 30.0,
        y: 15.0,
    }
}

/// The getters' view, checked against what the control draws.
fn selected(g: &GlassChipGroup) -> Vec<usize> {
    let selected: Vec<usize> = (0..g.count())
        .filter(|&i| g.is_selected(i).expect("index below count"))
        .collect();
    assert_eq!(g.selected_lenses().len(), selected.len());
    assert_eq!(g.is_selected(g.count()), None);
    assert_eq!(g.is_selected(usize::MAX), None);
    selected
}

#[derive(Debug)]
enum Op {
    Toggle(usize),
    Key(KeyCode),
    Pointer(PointerEvent),
}

#[test]
fn new_group_reports_size_mode_and_nothing_selected() {
    let widths: [&[f32]; 3] = [&[], &[60.0], &[f32::NAN, -5.0, f32::INFINITY]];
    for widths in widths {
        for multi in [false, true] {
            let g = GlassChipGroup::new(f32::NAN, 0.0, -1.0, f32::INFINITY, widths, multi);
            assert_eq!(g.count(), widths.len());
            assert_eq!(g.multi_select(), multi);
            assert!(selected(&g).is_empty());
        }
    }
}

#[test]
fn getters_follow_every_way_of_changing_the_selection() {
    // Operation, then the selection of a single and of a multi group after it.
    let steps: [(Op, &[usize], &[usize]); 9] = [
        (Op::Toggle(1), &[1], &[1]),
        (Op::Toggle(2), &[2], &[1, 2]),
        (Op::Toggle(3), &[2], &[1, 2]),
        (Op::Toggle(usize::MAX), &[2], &[1, 2]),
        (Op::Pointer(click(0)), &[0], &[0, 1, 2]),
        (Op::Pointer(click(9)), &[0], &[0, 1, 2]),
        (Op::Key(KeyCode::End), &[0], &[0, 1, 2]),
        (Op::Key(KeyCode::Space), &[2], &[0, 1]),
        (Op::Key(KeyCode::Enter), &[], &[0, 1, 2]),
    ];
    let mut single = group(3, false);
    let mut multi = group(3, true);
    for (op, want_single, want_multi) in steps {
        for (g, want) in [(&mut single, want_single), (&mut multi, want_multi)] {
            match op {
                Op::Toggle(i) => {
                    let next = g.is_selected(i).map(|on| !on);
                    assert_eq!(g.toggle(i), next, "{op:?}");
                }
                Op::Key(key) => {
                    if let Some((i, on)) = g.on_key(key) {
                        assert_eq!(g.is_selected(i), Some(on), "{op:?}");
                    }
                }
                Op::Pointer(event) => {
                    if let Some((i, on)) = g.on_pointer(event) {
                        assert_eq!(g.is_selected(i), Some(on), "{op:?}");
                    }
                }
            }
            assert_eq!(selected(g), want, "{op:?}");
            assert_eq!(g.count(), 3, "{op:?}");
        }
        assert!(!single.multi_select());
        assert!(multi.multi_select());
    }
}

#[test]
fn empty_group_stays_empty() {
    let mut g = group(0, true);
    assert_eq!(g.toggle(0), None);
    assert_eq!(g.on_key(KeyCode::Space), None);
    assert_eq!(g.on_pointer(click(0)), None);
    assert_eq!(g.count(), 0);
    assert_eq!(g.is_selected(0), None);
    assert!(selected(&g).is_empty());
}
