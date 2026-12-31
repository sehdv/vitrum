Goal: Show rows and columns with sorting and selection
Owns: src/components/table.rs, tests/selfcheck_table.rs
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-components
Read first: openspec/changes/components/design.md and specs/components/spec.md.
Pattern to follow: src/components/select.rs and src/components/tab_strip.rs (struct, new, on_pointer, on_key, step, lens getters), Spring1D, UiRect.
Do not touch: committed selfcheck_ tests, other production files. In src/components/mod.rs (and src/lib.rs where the unit says so) add only your own lines; other builders do the same.
Stop rule: report a wrong or unclear spec instead of guessing.

Uses GlassScrollArea (unit 08): read its real API first.

`GlassScrollArea::thumb(axis)` takes a `PaginationAxis`. Tests start at once; there is no build lock.

## Produces
- `GlassTable::new(bounds: UiRect, columns: Vec<f32>, rows: usize, row_height: f32, header_height: f32)`
- `set_rows(usize)`, `visible_rows() -> Range<usize>`, `row_bounds(i) -> UiRect`, `column_bounds(c) -> UiRect`, `selected() -> &BTreeSet<usize>`, `focused() -> Option<usize>`, `sort() -> Option<(usize, bool)>` (column, ascending)
- `on_pointer(Modifiers, PointerEvent) -> TableEvent`, `on_key(Modifiers, KeyCode) -> TableEvent`, `on_wheel`, with Nothing, SelectionChanged, SortChanged, ColumnResized(usize), Opened(usize)
- `step(dt) -> bool`, `lenses() -> Vec<LensSpec>`: the focused row, the bars, never one per row.

## Behaviour
- The app owns the data and the order: vitrum only reports the sort the user wants. Pressing a header cycles ascending, descending, none.
- Selection as in Explorer: press selects one, Ctrl adds or removes, Shift selects from the anchor. Up, Down, PageUp, PageDown, Home and End move the focus and select; with Shift they extend, with Ctrl they only move the focus. Ctrl+A selects all, Space toggles the focused row, Enter and a second press within 0.5 s of step time on the same row give Opened.
- Dragging the border between two headers (4 px to each side) changes the width of the left column, at least 24 px.
- The focused row is always scrolled into view after a key.
- set_rows drops selected rows that no longer exist and keeps the rest.
- The cost of step, pointer events and lenses does not grow with the number of rows. Selecting all of 100000 rows may take time once; if BTreeSet makes that slower than 20 ms, report it.

Check: `cargo test -p vitrum --test selfcheck_table`
Expected size: about 330 lines plus tests.
