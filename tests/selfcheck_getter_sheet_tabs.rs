//! `GlassSheetTabs::count` must give the row count that the rail itself uses.

use vitrum::KeyCode;
use vitrum::components::{GlassSheetTabs, PointerEvent, UiRect};

fn rail(count: usize) -> GlassSheetTabs {
    GlassSheetTabs::new(UiRect::new(0.0, 0.0, 100.0, 400.0), 36.0, 6.0, count)
}

#[test]
fn count_is_what_select_and_on_key_use() {
    // (asked of new, rows the rail has)
    let table = [(0, 1), (1, 1), (2, 2), (7, 7), (usize::MAX, usize::MAX)];
    for (asked, rows) in table {
        let mut r = rail(asked);
        assert_eq!(r.count(), rows, "new({asked})");
        for index in [0, 1, rows, usize::MAX] {
            r.select(index);
            assert_eq!(r.active(), index.min(rows - 1), "select({index}), {asked}");
            assert_eq!(r.count(), rows, "select({index}), {asked}");
        }
        for key in [
            KeyCode::End,
            KeyCode::Down,
            KeyCode::Up,
            KeyCode::Right,
            KeyCode::Left,
            KeyCode::Home,
        ] {
            r.on_key(key);
            assert!(r.active() < r.count(), "{key:?}, {asked}");
            assert_eq!(r.count(), rows, "{key:?}, {asked}");
        }
        r.on_key(KeyCode::End);
        assert_eq!(r.active(), r.count() - 1, "End, {asked}");
    }
}

#[test]
fn count_is_the_rows_that_on_pointer_hits() {
    // Rows are 36 high and 42 apart; a hit slop of 10 is why the centre is used.
    // No `usize::MAX` here: a miss walks every row.
    for asked in [0, 1, 3, 8] {
        let mut r = rail(asked);
        let hits = (0..20)
            .filter(|row| {
                let y = *row as f32 * 42.0 + 30.0;
                r.on_pointer(PointerEvent::Down { x: 50.0, y }) == Some(*row)
            })
            .count();
        assert_eq!(r.count(), hits, "new({asked})");
    }
}
