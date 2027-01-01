//! `GlassPopover::count` tells the number of rows the popover really uses.

use vitrum::KeyCode;
use vitrum::components::{GlassPopover, PointerEvent};

#[test]
fn count_is_the_number_of_rows_in_use() {
    for (asked, rows) in [(0, 1), (1, 1), (2, 2), (7, 7), (usize::MAX, usize::MAX)] {
        let mut menu = GlassPopover::new(0.0, 0.0, 180.0, asked, 32.0);
        assert_eq!(menu.count(), rows, "new({asked})");

        // End picks the last row and Down wraps after it, so both follow the count.
        menu.on_key(KeyCode::End);
        assert_eq!(menu.hovered(), Some(menu.count() - 1), "End, {asked}");
        menu.on_key(KeyCode::Down);
        assert_eq!(menu.hovered(), Some(0), "Down, {asked}");
        menu.on_key(KeyCode::Up);
        assert_eq!(menu.hovered(), Some(rows - 1), "Up, {asked}");
        assert_eq!(menu.count(), rows, "keys, {asked}");

        for event in [
            PointerEvent::Move { x: 50.0, y: 20.0 },
            PointerEvent::Move {
                x: f32::NAN,
                y: f32::INFINITY,
            },
            PointerEvent::Leave,
            PointerEvent::Up { x: 50.0, y: 20.0 },
            PointerEvent::Down { x: 50.0, y: 20.0 },
        ] {
            menu.on_pointer(event);
            menu.step(f32::MAX);
            menu.step(f32::NAN);
            assert_eq!(menu.count(), rows, "{event:?}, {asked}");
        }
        assert!(!menu.is_open(), "{asked}");
        assert_eq!(menu.count(), rows, "closed, {asked}");
    }
}

#[test]
fn rows_past_the_count_cannot_be_picked() {
    for asked in [0, 1, 3] {
        let mut menu = GlassPopover::new(0.0, 0.0, 180.0, asked, 32.0);
        // The middle of the row one past the end: the bottom pad and its margin.
        let y = 6.0 + menu.count() as f32 * 32.0 + 10.0;
        assert_eq!(menu.on_pointer(PointerEvent::Down { x: 50.0, y }), None);
        menu.on_pointer(PointerEvent::Move { x: 50.0, y });
        assert_eq!(menu.hovered(), None, "{asked}");
    }
}
