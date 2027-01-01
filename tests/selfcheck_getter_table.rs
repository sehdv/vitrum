//! `GlassTable` tells how many rows and columns it has, also those out of view.

use vitrum::components::{GlassTable, PointerEvent, TableEvent, UiRect};
use vitrum::{KeyCode, Modifiers};

fn table(columns: Vec<f32>, rows: usize, size: f32) -> GlassTable {
    let bounds = UiRect::new(0.0, 0.0, size, size);
    GlassTable::new(bounds, columns, rows, 20.0, 30.0)
}

#[test]
fn counts_all_rows_and_columns() {
    let cases: [(&str, Vec<f32>, usize, f32); 9] = [
        ("plain", vec![50.0; 3], 5, 200.0),
        ("far out of view", vec![500.0; 40], 100_000, 100.0),
        ("no rows", vec![50.0; 2], 0, 200.0),
        ("no columns", vec![], 4, 200.0),
        ("empty", vec![], 0, 200.0),
        ("no size", vec![50.0; 2], 7, 0.0),
        ("nan size", vec![f32::NAN, -1.0, f32::INFINITY], 7, f32::NAN),
        ("negative size", vec![0.0], 1, -10.0),
        ("most rows", vec![50.0], usize::MAX, 200.0),
    ];
    for (name, columns, rows, size) in cases {
        let count = columns.len();
        let t = table(columns, rows, size);
        assert_eq!((t.rows(), t.columns()), (rows, count), "{name}");
    }
}

#[test]
fn counts_hold_through_input_and_follow_set_rows() {
    let mut t = table(vec![50.0; 6], 100, 100.0);
    let none = Modifiers::default();
    for key in [KeyCode::End, KeyCode::Space, KeyCode::Enter, KeyCode::Home] {
        t.on_key(none, key);
        assert_eq!((t.rows(), t.columns()), (100, 6), "{key:?}");
    }
    // Sort by the first column, then widen it.
    let sorted = t.on_pointer(none, PointerEvent::Down { x: 10.0, y: 10.0 });
    assert_eq!(sorted, TableEvent::SortChanged);
    t.on_pointer(none, PointerEvent::Down { x: 50.0, y: 10.0 });
    let resized = t.on_pointer(none, PointerEvent::Move { x: 300.0, y: 10.0 });
    assert_eq!(resized, TableEvent::ColumnResized(0));
    t.on_pointer(none, PointerEvent::Up { x: 300.0, y: 10.0 });
    t.on_wheel([-1e9, -1e9]);
    t.step(1.0);
    assert_eq!((t.rows(), t.columns()), (100, 6), "pointer");

    for rows in [3, 0, 1_000] {
        t.set_rows(rows);
        assert_eq!((t.rows(), t.columns()), (rows, 6), "set_rows({rows})");
    }
}
