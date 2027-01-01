//! `GlassCommandBar::count`: the number of rows the control wraps and hit-tests with.

use vitrum::components::{CommandKey, GlassCommandBar, PointerEvent};

const HEADER: f32 = 48.0;
const ROW: f32 = 36.0;

#[derive(Debug, Clone, Copy)]
enum Act {
    Key(CommandKey),
    Move(usize),
    Click(usize),
    Outside,
    Leave,
    Step(f32),
}

fn bar(items: usize) -> GlassCommandBar {
    GlassCommandBar::new(0.0, 0.0, 460.0, HEADER, ROW, items)
}

/// Middle of row `index`; for `index == count` this is the padding below the last row.
fn row_y(index: usize) -> f32 {
    HEADER + index as f32 * ROW + 2.0
}

fn apply(b: &mut GlassCommandBar, act: Act) {
    match act {
        Act::Key(key) => {
            b.on_key(key);
        }
        Act::Move(i) => {
            b.on_pointer(PointerEvent::Move {
                x: 100.0,
                y: row_y(i),
            });
        }
        Act::Click(i) => {
            b.on_pointer(PointerEvent::Down {
                x: 100.0,
                y: row_y(i),
            });
        }
        Act::Outside => {
            b.on_pointer(PointerEvent::Down {
                x: f32::NAN,
                y: f32::INFINITY,
            });
        }
        Act::Leave => {
            b.on_pointer(PointerEvent::Leave);
        }
        Act::Step(dt) => {
            b.step(dt);
        }
    }
}

#[test]
fn count_is_the_clamped_item_count() {
    for (given, want) in [(0, 1), (1, 1), (2, 2), (7, 7), (usize::MAX, usize::MAX)] {
        assert_eq!(bar(given).count(), want, "new with {given}");
    }
    let odd = GlassCommandBar::new(f32::NAN, f32::INFINITY, -1.0, f32::NAN, 0.0, 3);
    assert_eq!(odd.count(), 3);
}

#[test]
fn count_does_not_change_with_use() {
    let acts = [
        Act::Key(CommandKey::Up),
        Act::Key(CommandKey::Down),
        Act::Move(1),
        Act::Move(usize::MAX),
        Act::Click(usize::MAX),
        Act::Leave,
        Act::Step(0.016),
        Act::Step(f32::NAN),
        Act::Click(0),
        Act::Key(CommandKey::Down),
        Act::Outside,
        Act::Key(CommandKey::Enter),
        Act::Key(CommandKey::Escape),
    ];
    for items in [0, 1, 4, usize::MAX] {
        let mut b = bar(items);
        let want = b.count();
        for act in acts {
            apply(&mut b, act);
            assert_eq!(b.count(), want, "{items} items after {act:?}");
            assert!(b.selected() < b.count(), "{items} items after {act:?}");
        }
    }
}

#[test]
fn keyboard_wraps_at_count() {
    for items in [0, 1, 2, 5, usize::MAX] {
        let mut b = bar(items);
        b.on_key(CommandKey::Up);
        assert_eq!(b.selected(), b.count() - 1, "Up from the first of {items}");
        b.on_key(CommandKey::Down);
        assert_eq!(b.selected(), 0, "Down from the last of {items}");
    }
}

#[test]
fn pointer_reaches_exactly_count_rows() {
    for items in [0, 1, 2, 5] {
        let count = bar(items).count();
        let click = |index| {
            bar(items).on_pointer(PointerEvent::Down {
                x: 100.0,
                y: row_y(index),
            })
        };
        assert_eq!(click(count - 1), Some(count - 1), "last row of {items}");
        assert_eq!(click(count), None, "past the last row of {items}");
    }
}
