//! Table: geometry, sorting, selection, keys, opening, column resize, lenses and cost.

use std::ops::Range;

use vitrum::components::{GlassTable, PointerEvent, TableEvent, UiRect};
use vitrum::{KeyCode, Modifiers};

use TableEvent::{ColumnResized, Nothing, Opened, SelectionChanged, SortChanged};

const NONE: Modifiers = Modifiers::NONE;
const CTRL: Modifiers = Modifiers::CTRL;
const BOTH: Modifiers = Modifiers::CTRL_SHIFT;
const SHIFT: Modifiers = Modifiers {
    shift: true,
    ..Modifiers::NONE
};

/// A 200 x 130 table at (10, 20): header 30, body from y 50 to 150, rows 20 high, 5 in view.
/// The columns fit: their right edges are at x 70, 150 and 190.
fn table(rows: usize) -> GlassTable {
    let bounds = UiRect::new(10.0, 20.0, 200.0, 130.0);
    GlassTable::new(bounds, vec![60.0, 80.0, 40.0], rows, 20.0, 30.0)
}

/// Columns 360 wide, so both bars exist.
fn wide(rows: usize) -> GlassTable {
    let bounds = UiRect::new(10.0, 20.0, 200.0, 130.0);
    GlassTable::new(bounds, vec![120.0; 3], rows, 20.0, 30.0)
}

fn down(t: &mut GlassTable, mods: Modifiers, x: f32, y: f32) -> TableEvent {
    t.on_pointer(mods, PointerEvent::Down { x, y })
}

fn drag(t: &mut GlassTable, x: f32, y: f32) -> TableEvent {
    t.on_pointer(NONE, PointerEvent::Move { x, y })
}

fn up(t: &mut GlassTable, x: f32, y: f32) -> TableEvent {
    t.on_pointer(NONE, PointerEvent::Up { x, y })
}

/// Presses the middle of row `i`, which must be in view at offset 0.
fn press(t: &mut GlassTable, mods: Modifiers, i: usize) -> TableEvent {
    down(t, mods, 30.0, 60.0 + 20.0 * i as f32)
}

fn settle(t: &mut GlassTable) {
    for _ in 0..5000 {
        if !t.step(0.01) {
            return;
        }
    }
    panic!("never rests: {t:?}");
}

fn selected(t: &GlassTable) -> Vec<usize> {
    t.selected().iter().copied().collect()
}

fn near(a: f32, b: f32) {
    assert!((a - b).abs() < 0.01, "{a} != {b}");
}

fn rect(r: UiRect, want: [f32; 4]) {
    for (got, want) in [r.x, r.y, r.width, r.height].into_iter().zip(want) {
        near(got, want);
    }
}

/// The lens of the focused row, told from the bars by its width.
fn row_lens(t: &GlassTable) -> Option<[f32; 2]> {
    let lens = t
        .lenses()
        .into_iter()
        .find(|l| l.width > 150.0 && l.height <= 20.0)?;
    Some([lens.y, lens.height])
}

#[test]
fn geometry_follows_the_scroll_position() {
    let mut t = table(100);
    assert_eq!(t.visible_rows(), 0..5);
    rect(t.row_bounds(0), [10.0, 50.0, 200.0, 20.0]);
    rect(t.row_bounds(7), [10.0, 190.0, 200.0, 20.0]);
    rect(t.column_bounds(0), [10.0, 20.0, 60.0, 130.0]);
    rect(t.column_bounds(2), [150.0, 20.0, 40.0, 130.0]);
    near(t.column_bounds(3).width, 0.0);
    assert!(t.on_wheel([0.0, 30.0]));
    settle(&mut t);
    assert_eq!(t.visible_rows(), 1..7);
    rect(t.row_bounds(1), [10.0, 40.0, 200.0, 20.0]);
    assert!(t.on_wheel([0.0, 1e9]));
    settle(&mut t);
    assert_eq!(t.visible_rows(), 95..100);
    rect(t.row_bounds(99), [10.0, 130.0, 200.0, 20.0]);

    let mut t = wide(100);
    assert!(t.on_wheel([50.0, 0.0]));
    settle(&mut t);
    rect(t.column_bounds(1), [80.0, 20.0, 120.0, 130.0]);
    rect(t.row_bounds(0), [10.0, 50.0, 200.0, 20.0]);
}

#[test]
fn ranges_stay_inside_the_rows_for_any_size() {
    let cases: [(usize, f32, f32, Range<usize>); 7] = [
        (0, 20.0, 30.0, 0..0),
        (3, 20.0, 30.0, 0..3),
        (100, f32::NAN, 30.0, 0..100),
        (100, 0.0, 30.0, 0..100),
        (100, 20.0, 0.0, 0..7),
        (100, 20.0, 1000.0, 0..0),
        (100, 20.0, f32::NAN, 0..7),
    ];
    for (rows, row_height, header, want) in cases {
        let bounds = UiRect::new(0.0, 0.0, 200.0, 130.0);
        let mut t = GlassTable::new(bounds, vec![50.0], rows, row_height, header);
        assert_eq!(t.visible_rows(), want, "{rows} {row_height} {header}");
        // Bouncing past either end never leaves the rows.
        for to in [-1e6, 1e6] {
            down(&mut t, NONE, 100.0, 100.0);
            t.on_wheel([0.0, to]);
            for _ in 0..50 {
                t.step(0.016);
                let v = t.visible_rows();
                assert!(v.start <= v.end && v.end <= rows, "{v:?}");
            }
        }
    }
    let t = GlassTable::new(
        UiRect::new(0.0, 0.0, 200.0, 130.0),
        vec![f32::NAN, -5.0, 0.0, 50.0],
        1,
        20.0,
        30.0,
    );
    for (c, width) in [24.0, 24.0, 24.0, 50.0].into_iter().enumerate() {
        near(t.column_bounds(c).width, width);
    }
}

#[test]
fn a_header_press_cycles_the_sort_and_changes_nothing_else() {
    let mut t = table(10);
    press(&mut t, NONE, 2);
    for (x, want) in [
        (30.0, Some((0, true))),
        (30.0, Some((0, false))),
        (30.0, None),
        (30.0, Some((0, true))),
        (100.0, Some((1, true))),
        (170.0, Some((2, true))),
    ] {
        assert_eq!(down(&mut t, NONE, x, 35.0), SortChanged);
        assert_eq!(up(&mut t, x, 35.0), Nothing);
        assert_eq!(t.sort(), want);
        assert_eq!((selected(&t), t.focused()), (vec![2], Some(2)));
        assert_eq!(t.visible_rows(), 0..5);
    }
    // Right of the last column, and outside the table.
    for (x, y) in [(200.0, 35.0), (5.0, 35.0), (30.0, 10.0), (30.0, 200.0)] {
        assert_eq!(down(&mut t, NONE, x, y), Nothing);
    }
    assert_eq!((selected(&t), t.sort()), (vec![2], Some((2, true))));
}

#[test]
fn presses_select_as_in_explorer() {
    let mut t = table(5);
    // (modifiers, row, event, selection)
    let steps: [(Modifiers, usize, TableEvent, &[usize]); 11] = [
        (NONE, 1, SelectionChanged, &[1]),
        (CTRL, 3, SelectionChanged, &[1, 3]),
        (CTRL, 1, SelectionChanged, &[3]),
        // The anchor is the last Ctrl press, row 1.
        (SHIFT, 2, SelectionChanged, &[1, 2]),
        (SHIFT, 4, SelectionChanged, &[1, 2, 3, 4]),
        (SHIFT, 4, Nothing, &[1, 2, 3, 4]),
        (SHIFT, 0, SelectionChanged, &[0, 1]),
        (CTRL, 4, SelectionChanged, &[0, 1, 4]),
        (BOTH, 3, SelectionChanged, &[0, 1, 3, 4]),
        (BOTH, 3, Nothing, &[0, 1, 3, 4]),
        (NONE, 2, SelectionChanged, &[2]),
    ];
    for (n, (mods, row, event, want)) in steps.into_iter().enumerate() {
        t.step(1.0);
        assert_eq!(press(&mut t, mods, row), event, "step {n}");
        assert_eq!(selected(&t), want, "step {n}");
        assert_eq!(t.focused(), Some(row), "step {n}");
    }
    t.step(1.0);
    assert_eq!(press(&mut t, NONE, 2), Nothing);
    // Without an earlier press, Shift starts at the pressed row.
    let mut t = table(5);
    assert_eq!(press(&mut t, SHIFT, 3), SelectionChanged);
    assert_eq!(selected(&t), [3]);
}

#[test]
fn a_plain_press_below_the_rows_clears_the_selection() {
    let mut t = table(2);
    assert_eq!(down(&mut t, NONE, 30.0, 140.0), Nothing);
    press(&mut t, NONE, 1);
    for mods in [CTRL, SHIFT, BOTH] {
        assert_eq!(down(&mut t, mods, 30.0, 140.0), Nothing);
        assert_eq!(selected(&t), [1]);
    }
    assert_eq!(down(&mut t, NONE, 30.0, 140.0), SelectionChanged);
    assert_eq!((selected(&t), t.focused()), (vec![], Some(1)));
}

#[test]
fn movement_keys_focus_select_and_extend() {
    use KeyCode::{Down, End, Home, PageDown, PageUp, Up};
    for (key, from, to) in [
        (Up, 10, 9),
        (Down, 10, 11),
        (PageUp, 10, 5),
        (PageDown, 10, 15),
        (Home, 10, 0),
        (End, 10, 29),
        (Up, 0, 0),
        (Down, 29, 29),
        (PageUp, 2, 0),
        (PageDown, 27, 29),
    ] {
        for mods in [NONE, SHIFT, CTRL, BOTH] {
            let mut t = wide(30);
            t.on_wheel([70.0, 0.0]);
            settle(&mut t);
            // Row 10 is reached by keys, with another row kept selected for Ctrl+Shift.
            t.on_key(NONE, Home);
            for _ in 0..from {
                t.on_key(CTRL, Down);
            }
            t.on_key(CTRL, KeyCode::Space);
            t.on_key(CTRL, KeyCode::Space);
            let before = selected(&t);
            let range: Vec<usize> = (from.min(to)..=from.max(to)).collect();
            let mut added = before.clone();
            added.extend(&range);
            added.sort_unstable();
            added.dedup();
            let want = match mods {
                NONE => vec![to],
                SHIFT => range,
                CTRL => before.clone(),
                _ => added,
            };
            let event = t.on_key(mods, key);
            let changed = if want == before {
                Nothing
            } else {
                SelectionChanged
            };
            assert_eq!(event, changed, "{key:?} {from} {mods:?}");
            assert_eq!(selected(&t), want, "{key:?} {from} {mods:?}");
            assert_eq!(t.focused(), Some(to));
            settle(&mut t);
            let row = t.row_bounds(to);
            assert!(row.y > 49.99 && row.y + row.height < 150.01, "{row:?}");
            near(t.column_bounds(0).x, -60.0);
        }
    }
}

#[test]
fn keys_without_focus_or_rows() {
    use KeyCode::{Down, End, Enter, Home, PageDown, PageUp, Space, Up};
    for (key, to) in [
        (Up, 0),
        (Down, 0),
        (PageUp, 0),
        (PageDown, 0),
        (Home, 0),
        (End, 9),
    ] {
        let mut t = table(10);
        assert_eq!(t.on_key(NONE, key), SelectionChanged);
        assert_eq!((selected(&t), t.focused()), (vec![to], Some(to)));
    }
    for mods in [NONE, SHIFT, CTRL, BOTH] {
        for key in [
            Up,
            Down,
            PageUp,
            PageDown,
            Home,
            End,
            Enter,
            Space,
            KeyCode::Char('a'),
        ] {
            let mut t = table(0);
            assert_eq!(t.on_key(mods, key), Nothing);
            assert_eq!((selected(&t), t.focused()), (vec![], None));
        }
    }
    let mut t = table(10);
    let alt = Modifiers { alt: true, ..NONE };
    let meta = Modifiers { meta: true, ..NONE };
    for (mods, key) in [
        (NONE, Enter),
        (NONE, Space),
        (NONE, KeyCode::Left),
        (NONE, KeyCode::Right),
        (NONE, KeyCode::Char('a')),
        (NONE, KeyCode::Escape),
        (alt, Down),
        (meta, Down),
    ] {
        assert_eq!(t.on_key(mods, key), Nothing, "{mods:?} {key:?}");
        assert_eq!((selected(&t), t.focused()), (vec![], None));
    }
}

#[test]
fn select_all_toggle_and_enter() {
    let mut t = table(50);
    press(&mut t, NONE, 1);
    for c in ['a', 'A'] {
        t.on_key(CTRL, KeyCode::Char(c));
        assert_eq!(t.selected().len(), 50);
        assert_eq!(t.on_key(CTRL, KeyCode::Char(c)), Nothing);
    }
    assert_eq!(t.focused(), Some(1));
    assert_eq!(t.on_key(NONE, KeyCode::Space), SelectionChanged);
    assert!(!t.selected().contains(&1) && t.selected().len() == 49);
    assert_eq!(t.on_key(NONE, KeyCode::Space), SelectionChanged);
    assert!(t.selected().contains(&1));
    // A focused row that was scrolled away comes back.
    t.on_wheel([0.0, 500.0]);
    settle(&mut t);
    assert_eq!(t.on_key(NONE, KeyCode::Enter), Opened(1));
    settle(&mut t);
    assert!(t.visible_rows().contains(&1));
}

#[test]
fn a_second_plain_press_within_half_a_second_opens() {
    // (seconds between, second row, modifiers, event)
    for (wait, row, mods, want) in [
        (0.0, 1, NONE, Opened(1)),
        (0.25, 1, NONE, Opened(1)),
        (0.5, 1, NONE, Opened(1)),
        (0.51, 1, NONE, Nothing),
        (3.0, 1, NONE, Nothing),
        (0.1, 2, NONE, SelectionChanged),
        (0.1, 1, CTRL, SelectionChanged),
        (0.1, 1, SHIFT, Nothing),
    ] {
        let mut t = table(3);
        press(&mut t, NONE, 1);
        assert!(t.step(0.0), "the window is open");
        t.step(wait);
        assert_eq!(press(&mut t, mods, row), want, "{wait} {row} {mods:?}");
    }
    let mut t = table(3);
    press(&mut t, NONE, 1);
    assert_eq!(press(&mut t, NONE, 1), Opened(1));
    assert_eq!(press(&mut t, NONE, 1), Nothing, "a third press starts over");
    assert!(t.step(0.25));
    assert!(!t.step(0.3), "nothing left to wait for");
    // A modified press, a key or a header press between the two starts over.
    let between: [fn(&mut GlassTable); 3] = [
        |t| {
            press(t, CTRL, 1);
        },
        |t| {
            t.on_key(NONE, KeyCode::Down);
        },
        |t| {
            down(t, NONE, 30.0, 35.0);
        },
    ];
    for action in between {
        let mut t = table(3);
        press(&mut t, NONE, 1);
        action(&mut t);
        assert!(!matches!(press(&mut t, NONE, 1), Opened(_)));
    }
}

#[test]
fn dragging_a_border_resizes_the_left_column() {
    for (column, edge) in [(0, 70.0), (1, 150.0), (2, 190.0)] {
        for off in [-4.0, 0.0, 4.0] {
            let mut t = table(10);
            let width = t.column_bounds(column).width;
            assert_eq!(down(&mut t, NONE, edge + off, 35.0), Nothing);
            assert_eq!(drag(&mut t, edge + off + 30.0, 90.0), ColumnResized(column));
            near(t.column_bounds(column).width, width + 30.0);
            assert_eq!(drag(&mut t, edge + off + 30.0, 35.0), Nothing);
            assert_eq!(drag(&mut t, -500.0, 35.0), ColumnResized(column));
            near(t.column_bounds(column).width, 24.0);
            assert_eq!(drag(&mut t, f32::NAN, 35.0), Nothing);
            near(t.column_bounds(column).width, 24.0);
            assert_eq!(up(&mut t, 100.0, 35.0), Nothing);
            assert_eq!(drag(&mut t, 100.0, 35.0), Nothing);
            near(t.column_bounds(column).width, 24.0);
            assert_eq!((t.sort(), selected(&t)), (None, vec![]));
        }
    }
    let mut t = table(10);
    down(&mut t, NONE, 70.0, 35.0);
    t.on_pointer(NONE, PointerEvent::Leave);
    assert_eq!(drag(&mut t, 100.0, 35.0), Nothing);
    near(t.column_bounds(0).width, 60.0);
    // 5 px away is a header press.
    assert_eq!(down(&mut t, NONE, 75.0, 35.0), SortChanged);
    // The border moves with the horizontal scroll.
    let mut t = wide(10);
    t.on_wheel([50.0, 0.0]);
    settle(&mut t);
    assert_eq!(down(&mut t, NONE, 80.0, 35.0), Nothing);
    assert_eq!(drag(&mut t, 90.0, 35.0), ColumnResized(0));
    near(t.column_bounds(0).width, 130.0);
}

#[test]
fn a_bar_takes_the_press_only_while_it_shows() {
    let mut t = table(100);
    // The strip of the vertical bar; faded at first, so the press selects.
    assert_eq!(down(&mut t, NONE, 205.0, 60.0), SelectionChanged);
    up(&mut t, 205.0, 60.0);
    drag(&mut t, 205.0, 60.0);
    assert!(t.lenses().len() == 2, "the row and the shown bar");
    // A press on the thumb drags it, not the selection.
    assert_eq!(down(&mut t, NONE, 205.0, 55.0), Nothing);
    assert_eq!(drag(&mut t, 205.0, 95.0), Nothing);
    assert_eq!(up(&mut t, 205.0, 95.0), Nothing);
    assert!(t.visible_rows().start > 20);
    assert_eq!(selected(&t), [0]);
    // A press on the track pages.
    let before = t.visible_rows().start;
    assert_eq!(down(&mut t, NONE, 205.0, 145.0), Nothing);
    up(&mut t, 205.0, 145.0);
    settle(&mut t);
    assert!(t.visible_rows().start > before);
    assert_eq!(selected(&t), [0]);
}

#[test]
fn dragging_on_rows_does_not_scroll() {
    let mut t = table(100);
    press(&mut t, NONE, 4);
    drag(&mut t, 30.0, 55.0);
    up(&mut t, 30.0, 55.0);
    settle(&mut t);
    assert_eq!(t.visible_rows(), 0..5);
}

#[test]
fn set_rows_keeps_what_still_exists() {
    let mut t = table(100);
    for (mods, row) in [(NONE, 0), (CTRL, 2), (CTRL, 4)] {
        press(&mut t, mods, row);
    }
    t.set_rows(3);
    assert_eq!((selected(&t), t.focused()), (vec![0, 2], Some(2)));
    assert_eq!(t.visible_rows(), 0..3);
    // The anchor was row 4 and is now the last row.
    t.step(1.0);
    press(&mut t, SHIFT, 1);
    assert_eq!(selected(&t), [1, 2]);
    t.set_rows(0);
    assert_eq!((selected(&t), t.focused()), (vec![], None));
    t.set_rows(10);
    assert_eq!((selected(&t), t.focused()), (vec![], None));
    // A removed row does not count towards a double press.
    press(&mut t, NONE, 4);
    t.set_rows(3);
    t.set_rows(10);
    assert_eq!(press(&mut t, NONE, 4), SelectionChanged);
    // Scrolled past the new end, the view comes back.
    let mut t = table(100);
    t.on_key(NONE, KeyCode::End);
    settle(&mut t);
    t.set_rows(10);
    settle(&mut t);
    assert_eq!(t.visible_rows(), 5..10);
}

#[test]
fn the_focused_row_and_the_bars_are_the_only_lenses() {
    let mut t = table(100);
    assert!(t.lenses().is_empty());
    press(&mut t, NONE, 1);
    assert_eq!(row_lens(&t), Some([70.0, 20.0]));
    t.on_wheel([0.0, 30.0]);
    settle(&mut t);
    assert_eq!(row_lens(&t), Some([50.0, 10.0]), "clipped under the header");
    t.on_wheel([0.0, 100.0]);
    settle(&mut t);
    assert_eq!(row_lens(&t), None);

    let mut t = wide(100);
    t.on_key(CTRL, KeyCode::Char('a'));
    t.on_key(NONE, KeyCode::Down);
    t.on_key(CTRL, KeyCode::Char('a'));
    t.on_wheel([10.0, 10.0]);
    t.step(0.01);
    assert_eq!(t.lenses().len(), 3);
}

#[test]
fn cost_does_not_grow_with_the_rows() {
    // A loop over a thousand million rows would take seconds.
    let start = std::time::Instant::now();
    let mut t = table(1_000_000_000);
    for _ in 0..100 {
        press(&mut t, NONE, 2);
        press(&mut t, CTRL, 3);
        press(&mut t, SHIFT, 4);
        down(&mut t, NONE, 30.0, 35.0);
        drag(&mut t, 100.0, 100.0);
        t.on_key(NONE, KeyCode::Down);
        t.on_key(CTRL, KeyCode::End);
        t.on_key(NONE, KeyCode::PageUp);
        t.on_wheel([0.0, 100.0]);
        t.step(0.016);
        assert!(t.visible_rows().len() <= 7);
        assert!(t.lenses().len() <= 3);
    }
    t.set_rows(1_000_000_000);
    assert!(start.elapsed().as_secs_f32() < 1.0, "{:?}", start.elapsed());

    let mut t = table(100_000);
    let start = std::time::Instant::now();
    assert_eq!(t.on_key(CTRL, KeyCode::Char('a')), SelectionChanged);
    println!("select all of 100000 rows: {:?}", start.elapsed());
    assert_eq!(t.selected().len(), 100_000);
}

// Attack: many inputs against a model written from the rules, and the edges.

/// Where a press on the showing part of row `i` lands, clear of the vertical bar.
fn point_on(t: &GlassTable, i: usize) -> Option<f32> {
    let row = t.row_bounds(i);
    let (top, bottom) = (row.y.max(50.0), (row.y + row.height).min(150.0));
    (bottom - top > 0.5).then_some(0.5 * (top + bottom))
}

#[derive(Default)]
struct Model {
    rows: usize,
    selected: std::collections::BTreeSet<usize>,
    focused: Option<usize>,
    anchor: Option<usize>,
    pressed: Option<(usize, f32)>,
}

impl Model {
    fn changed(&mut self, want: std::collections::BTreeSet<usize>) -> TableEvent {
        let changed = want != self.selected;
        self.selected = want;
        if changed { SelectionChanged } else { Nothing }
    }

    fn to(&mut self, mods: Modifiers, from: Option<usize>, to: usize) -> TableEvent {
        self.focused = Some(to);
        if mods.shift {
            let a = *self.anchor.get_or_insert(from.unwrap_or(to));
            let mut want = if mods.ctrl {
                self.selected.clone()
            } else {
                Default::default()
            };
            want.extend(a.min(to)..=a.max(to));
            self.changed(want)
        } else {
            self.anchor = Some(to);
            self.changed([to].into())
        }
    }

    fn toggle(&mut self, row: usize) -> TableEvent {
        self.anchor = Some(row);
        let mut want = self.selected.clone();
        if !want.remove(&row) {
            want.insert(row);
        }
        self.changed(want)
    }

    fn press(&mut self, mods: Modifiers, row: usize) -> TableEvent {
        let last = self.pressed.take();
        let from = self.focused.replace(row);
        if mods.shift {
            self.to(mods, from, row)
        } else if mods.ctrl {
            self.toggle(row)
        } else if last.is_some_and(|(r, age)| r == row && age <= 0.5) {
            Opened(row)
        } else {
            self.pressed = Some((row, 0.0));
            self.to(mods, from, row)
        }
    }

    fn key(&mut self, mods: Modifiers, key: KeyCode, page: usize) -> TableEvent {
        self.pressed = None;
        if self.rows == 0 {
            return Nothing;
        }
        let (last, from) = (self.rows - 1, self.focused);
        let at = from.unwrap_or(0) as isize;
        let step = |by: isize| match from {
            None => 0,
            Some(_) => (at + by).clamp(0, last as isize) as usize,
        };
        let to = match key {
            KeyCode::Up => step(-1),
            KeyCode::Down => step(1),
            KeyCode::PageUp => step(-(page as isize)),
            KeyCode::PageDown => step(page as isize),
            KeyCode::Home => 0,
            KeyCode::End => last,
            KeyCode::Char('a') if mods.ctrl => return self.changed((0..=last).collect()),
            KeyCode::Space => return from.map_or(Nothing, |row| self.toggle(row)),
            KeyCode::Enter => return from.map_or(Nothing, Opened),
            _ => return Nothing,
        };
        if mods.ctrl && !mods.shift {
            self.focused = Some(to);
            return Nothing;
        }
        self.to(mods, from, to)
    }
}

#[test]
fn random_input_matches_a_model_of_the_rules() {
    use KeyCode::{Char, Down, End, Enter, Home, Left, PageDown, PageUp, Space, Up};
    let keys = [
        Up,
        Down,
        PageUp,
        PageDown,
        Home,
        End,
        Enter,
        Space,
        Char('a'),
        Left,
    ];
    let mods = [NONE, NONE, SHIFT, CTRL, BOTH];
    let mut seed = 1_u64;
    let mut pick = move |n: usize| {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (seed >> 33) as usize % n
    };
    let (mut presses, mut pressed_keys, mut opened) = (0, 0, 0);
    for round in 0..200 {
        let height = [20.0, 17.3, 33.0, 150.0][round % 4];
        let rows = [0, 1, 2, 5, 6, 40][pick(6)];
        let bounds = UiRect::new(10.0, 20.0, 200.0, 130.0);
        let mut t = GlassTable::new(bounds, vec![60.0, 80.0], rows, height, 30.0);
        let mut m = Model {
            rows,
            ..Model::default()
        };
        for op in 0..150 {
            let at = format!("round {round} op {op} height {height}");
            match pick(8) {
                0..=2 => {
                    let visible = t.visible_rows();
                    if visible.is_empty() {
                        continue;
                    }
                    // Often the same row again, for double presses.
                    let row = match m.focused {
                        Some(f) if pick(2) == 0 && visible.contains(&f) => f,
                        _ => visible.start + pick(visible.len()),
                    };
                    let Some(y) = point_on(&t, row) else {
                        continue;
                    };
                    let mods = mods[pick(5)];
                    let want = m.press(mods, row);
                    assert_eq!(
                        down(&mut t, mods, 30.0, y),
                        want,
                        "{at} press {row} {mods:?}"
                    );
                    assert_eq!(up(&mut t, 30.0, y), Nothing);
                    presses += 1;
                    opened += usize::from(matches!(want, Opened(_)));
                }
                3..=5 => {
                    let (key, mods) = (keys[pick(keys.len())], mods[pick(5)]);
                    let page = ((100.0 / height) as usize).max(1);
                    let want = m.key(mods, key, page);
                    assert_eq!(t.on_key(mods, key), want, "{at} {key:?} {mods:?}");
                    pressed_keys += 1;
                    if let Some(f) = m.focused.filter(|_| key != Left && key != Char('a')) {
                        let mut rested = t.clone();
                        settle(&mut rested);
                        let row = rested.row_bounds(f);
                        let shown = (row.y + row.height).min(150.0) - row.y.max(50.0);
                        assert!(shown > row.height.min(100.0) - 0.01, "{at} {key:?} {row:?}");
                    }
                }
                6 => {
                    t.on_wheel([0.0, pick(200) as f32 - 100.0]);
                    let dt = [0.0, 0.016, 0.25, 0.6][pick(4)];
                    t.step(dt);
                    m.pressed = m
                        .pressed
                        .map(|(r, a)| (r, a + dt))
                        .filter(|&(_, a)| a <= 0.5);
                }
                _ => {
                    let rows = [0, 1, 3, 6, 40][pick(5)];
                    t.set_rows(rows);
                    m.rows = rows;
                    m.selected.retain(|&r| r < rows);
                    let clamp = |r: Option<usize>| r.filter(|_| rows > 0).map(|r| r.min(rows - 1));
                    m.focused = clamp(m.focused);
                    m.anchor = clamp(m.anchor);
                    m.pressed = m.pressed.filter(|&(r, _)| r < rows);
                }
            }
            assert_eq!(t.selected(), &m.selected, "{at}");
            assert_eq!(t.focused(), m.focused, "{at}");
            assert!(t.lenses().len() <= 2, "{at}");
            let visible = t.visible_rows();
            assert!(
                visible.end <= m.rows && visible.start <= visible.end,
                "{at}"
            );
            if !visible.is_empty() {
                let (first, last) = (t.row_bounds(visible.start), t.row_bounds(visible.end - 1));
                assert!(first.y + first.height > 49.99 && last.y < 150.01, "{at}");
                // No row beside the range shows.
                if visible.start > 0 {
                    assert!(first.y < 50.01, "{at} {first:?}");
                }
                if visible.end < m.rows {
                    assert!(last.y + last.height > 149.99, "{at} {last:?}");
                }
            }
        }
    }
    assert!(
        presses > 4000 && pressed_keys > 8000 && opened > 100,
        "{presses} {pressed_keys} {opened}"
    );
}

#[test]
fn a_press_ends_a_bar_drag_that_never_got_its_release() {
    for (x, y) in [(30.0, 60.0), (30.0, 35.0), (500.0, 500.0)] {
        let mut t = table(100);
        drag(&mut t, 205.0, 60.0);
        assert_eq!(down(&mut t, NONE, 205.0, 55.0), Nothing);
        down(&mut t, NONE, x, y);
        drag(&mut t, 30.0, 120.0);
        settle(&mut t);
        assert_eq!(t.visible_rows(), 0..5, "press at {x} {y}");
    }
}

#[test]
fn the_lower_edge_is_outside_the_table() {
    let mut t = table(100);
    press(&mut t, NONE, 1);
    assert_eq!(down(&mut t, NONE, 30.0, 149.9), SelectionChanged);
    assert_eq!(selected(&t), [4]);
    for rows in [100, 2] {
        let mut t = table(rows);
        press(&mut t, NONE, 1);
        assert_eq!(down(&mut t, NONE, 30.0, 150.0), Nothing, "{rows}");
        assert_eq!((selected(&t), t.focused()), (vec![1], Some(1)));
    }
}

/// A name, what happens between the presses, and whether the second one opens.
type Between = (&'static str, fn(&mut GlassTable), bool);

#[test]
fn what_comes_between_two_presses_decides_whether_the_second_opens() {
    let cases: [Between; 7] = [
        (
            "release and move",
            |t| {
                up(t, 30.0, 80.0);
                drag(t, 31.0, 81.0);
            },
            true,
        ),
        (
            "leave",
            |t| {
                t.on_pointer(NONE, PointerEvent::Leave);
            },
            true,
        ),
        ("rows kept", |t| t.set_rows(50), true),
        (
            "another row under the pointer",
            |t| {
                t.on_wheel([0.0, 40.0]);
                for _ in 0..40 {
                    t.step(0.01);
                }
            },
            false,
        ),
        (
            "press outside",
            |t| {
                down(t, NONE, 500.0, 500.0);
            },
            false,
        ),
        (
            "press on the bar",
            |t| {
                drag(t, 205.0, 60.0);
                down(t, NONE, 205.0, 55.0);
                up(t, 205.0, 55.0);
            },
            false,
        ),
        (
            "broken time",
            |t| {
                t.step(f32::NAN);
                t.step(-1.0);
            },
            true,
        ),
    ];
    for (name, between, opens) in cases {
        let mut t = table(100);
        press(&mut t, NONE, 1);
        between(&mut t);
        assert_eq!(press(&mut t, NONE, 1) == Opened(1), opens, "{name}");
    }
    let mut t = table(100);
    press(&mut t, NONE, 1);
    t.step(f32::INFINITY);
    assert_ne!(press(&mut t, NONE, 1), Opened(1));
}

#[test]
fn every_header_pixel_sorts_or_resizes_as_the_rules_say() {
    let mut counts = [0; 3];
    for half in 0..=420 {
        let x = 5.0 + 0.5 * half as f32;
        let inside = (10.0..=210.0).contains(&x);
        let edge = [70.0, 150.0, 190.0]
            .iter()
            .position(|&e| (x - e).abs() <= 4.0)
            .filter(|_| inside);
        let column = [(10.0, 70.0), (70.0, 150.0), (150.0, 190.0)]
            .iter()
            .position(|&(a, b)| x >= a && x < b);
        let mut t = table(10);
        let event = down(&mut t, NONE, x, 35.0);
        let moved = drag(&mut t, x + 10.0, 35.0);
        if let Some(c) = edge {
            assert_eq!(
                (event, moved, t.sort()),
                (Nothing, ColumnResized(c), None),
                "{x}"
            );
            counts[0] += 1;
        } else if let Some(c) = column {
            assert_eq!(
                (event, moved, t.sort()),
                (SortChanged, Nothing, Some((c, true))),
                "{x}"
            );
            counts[1] += 1;
        } else {
            assert_eq!((event, moved, t.sort()), (Nothing, Nothing, None), "{x}");
            counts[2] += 1;
        }
    }
    assert_eq!(counts.iter().sum::<i32>(), 421);
    assert!(counts.iter().all(|&n| n > 20), "{counts:?}");
}

#[test]
fn broken_and_huge_input_does_not_panic() {
    let odd = [
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
        -1e30,
        0.0,
        1.0,
        1e30,
    ];
    let mut ran = 0;
    for &v in &odd {
        for rows in [0, 1, 7, usize::MAX] {
            let bounds = UiRect {
                x: v,
                y: v,
                width: v,
                height: v,
            };
            for bounds in [bounds, UiRect::new(10.0, 20.0, 200.0, 130.0)] {
                for columns in [vec![], vec![v; 3]] {
                    let mut t = GlassTable::new(bounds, columns, rows, v, v);
                    for key in [
                        KeyCode::End,
                        KeyCode::Down,
                        KeyCode::PageDown,
                        KeyCode::PageUp,
                        KeyCode::Space,
                        KeyCode::Home,
                        KeyCode::Enter,
                    ] {
                        t.on_key(NONE, key);
                        t.step(v);
                    }
                    for (x, y) in [(v, v), (v, 35.0), (30.0, v), (30.0, 60.0), (30.0, 35.0)] {
                        down(&mut t, NONE, x, y);
                        drag(&mut t, v, v);
                        up(&mut t, x, y);
                    }
                    t.on_wheel([v, v]);
                    t.step(0.016);
                    for lens in t.lenses() {
                        assert!(lens.x.is_finite() && lens.y.is_finite(), "{v} {lens:?}");
                    }
                    for r in [t.row_bounds(usize::MAX), t.column_bounds(usize::MAX)] {
                        assert!(r.x.is_finite() && r.y.is_finite(), "{v} {r:?}");
                    }
                    assert!(t.visible_rows().end <= rows);
                    assert!(t.focused().is_none_or(|f| f < rows));
                    ran += 1;
                }
            }
        }
    }
    assert_eq!(ran, 112);
}
