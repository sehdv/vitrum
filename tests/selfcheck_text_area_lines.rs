//! Up, Down, PageUp and PageDown over lines of different heights.

use vitrum::components::{GlassTextArea, TextLayout, UiRect};
use vitrum::{KeyCode, Modifiers, TextEvent};

const SHIFT: Modifiers = Modifiers {
    ctrl: false,
    alt: false,
    shift: true,
    meta: false,
};

/// Lines of chars 10 px wide: the top and height of each, and its length.
struct Lines(Vec<(f32, f32, usize)>);

impl Lines {
    /// Lines of ten chars stacked from `base`.
    fn stacked(base: f32, heights: &[f32]) -> Self {
        let mut top = base;
        let lines = heights.iter().map(|&h| {
            let line = (top, h, 10);
            top += h;
            line
        });
        Self(lines.collect())
    }
    fn text(&self) -> String {
        let lines: Vec<_> = self.0.iter().map(|l| "a".repeat(l.2)).collect();
        lines.join("\n")
    }
    fn start(&self, line: usize) -> usize {
        self.0[..line].iter().map(|l| l.2 + 1).sum()
    }
    fn last(&self) -> usize {
        self.0.len() - 1
    }
}

impl TextLayout for Lines {
    fn caret(&self, offset: usize) -> UiRect {
        let line = (0..self.last()).find(|&l| offset < self.start(l + 1));
        let line = line.unwrap_or(self.last());
        let (top, height, _) = self.0[line];
        let column = offset - self.start(line);
        UiRect::new(column as f32 * 10.0, top, 1.0, height)
    }
    fn offset_at(&self, [x, y]: [f32; 2]) -> usize {
        let line = (0..self.last()).find(|&l| y < self.0[l + 1].0);
        let line = line.unwrap_or(self.last());
        self.start(line) + ((x / 10.0).round().max(0.0) as usize).min(self.0[line].2)
    }
    fn height(&self) -> f32 {
        self.0.last().map_or(0.0, |l| l.0 + l.1)
    }
}

/// A focused area `view` high with the caret at `at`.
fn area(layout: &dyn TextLayout, text: &str, view: f32, at: usize) -> GlassTextArea {
    let mut a = GlassTextArea::new(UiRect::new(0.0, 0.0, 300.0, view), 100_000);
    a.set_focused(true);
    a.edit_mut().set_text(text);
    a.edit_mut().set_caret(at, false);
    a.text_changed(layout);
    a
}

/// Checks `key` from column 4 of every line, with and without Shift.
fn check(lines: &Lines, view: f32, key: KeyCode) {
    let up = matches!(key, KeyCode::Up | KeyCode::PageUp);
    for line in 0..=lines.last() {
        let from = lines.start(line) + 4;
        let next = if up {
            line.checked_sub(1)
        } else {
            (line < lines.last()).then_some(line + 1)
        };
        let want = match next {
            Some(l) => lines.start(l) + 4,
            None if up => 0,
            None => lines.text().len(),
        };
        for mods in [Modifiers::NONE, SHIFT] {
            let mut a = area(lines, &lines.text(), view, from);
            let event = a.on_key(mods, key, lines);
            let context = format!("{:?} view {view} line {line} {key:?}", lines.0);
            assert_eq!(a.edit().caret(), want, "{context}");
            let anchor = if mods.shift { from } else { want };
            let selected = anchor.min(want)..anchor.max(want);
            assert_eq!(a.edit().selection(), selected, "{context}");
            assert_eq!(event, TextEvent::Moved, "{context}");
        }
    }
}

#[test]
fn arrows_go_to_the_neighbouring_line_for_any_mix_of_heights() {
    for (base, heights) in [
        (0.0, [0.05, 1.0, 10.0, 40.0, 500.0]),
        (1.0e6, [1.0, 10.0, 14.7, 40.0, 500.0]),
    ] {
        for i in 0..125 {
            let three = [i, i / 5, i / 25].map(|k| heights[k % 5]);
            let lines = Lines::stacked(base, &three);
            check(&lines, 400.0, KeyCode::Up);
            check(&lines, 400.0, KeyCode::Down);
        }
    }
}

#[test]
fn page_keys_on_a_line_taller_than_the_view_go_to_the_neighbour() {
    for heights in [
        [100.0, 20.0, 20.0, 100.0],
        [20.0, 100.0, 1.0, 20.0],
        [500.0, 41.0, 500.0, 0.5],
    ] {
        let lines = Lines::stacked(0.0, &heights);
        for (line, &height) in heights.iter().enumerate() {
            for (key, next) in [
                (KeyCode::PageUp, line.checked_sub(1)),
                (KeyCode::PageDown, (line < 3).then_some(line + 1)),
            ] {
                let (Some(next), true) = (next, height > 40.0) else {
                    continue;
                };
                let mut a = area(&lines, &lines.text(), 40.0, lines.start(line) + 4);
                a.on_key(Modifiers::NONE, key, &lines);
                assert_eq!(
                    a.edit().caret(),
                    lines.start(next) + 4,
                    "{heights:?} {line}"
                );
            }
        }
    }
}

#[test]
fn page_keys_still_move_by_the_view_from_a_line_that_fits_in_it() {
    let lines = Lines::stacked(0.0, &[20.0; 9]);
    for (view, rows) in [(20.0, 1), (60.0, 3), (100.0, 5)] {
        let mut a = area(&lines, &lines.text(), view, 4);
        a.on_key(Modifiers::NONE, KeyCode::PageDown, &lines);
        assert_eq!(a.edit().caret(), lines.start(rows) + 4, "view {view}");
        a.on_key(Modifiers::NONE, KeyCode::PageUp, &lines);
        assert_eq!(a.edit().caret(), 4, "view {view}");
    }
}

#[test]
fn the_kept_x_survives_short_and_tall_lines() {
    let mut lines = Lines::stacked(0.0, &[90.0, 10.0, 40.0, 16.0]);
    lines.0[1].2 = 2;
    lines.0[2].2 = 7;
    let mut a = area(&lines, &lines.text(), 400.0, 9);
    for (key, line, column) in [
        (KeyCode::Down, 1, 2),
        (KeyCode::Down, 2, 7),
        (KeyCode::Down, 3, 9),
        (KeyCode::Up, 2, 7),
        (KeyCode::Up, 1, 2),
        (KeyCode::Up, 0, 9),
    ] {
        a.on_key(Modifiers::NONE, key, &lines);
        assert_eq!(a.edit().caret(), lines.start(line) + column, "{key:?}");
    }
}

/// A layout that finds the line by division.
struct Even(f32);

impl TextLayout for Even {
    fn caret(&self, offset: usize) -> UiRect {
        UiRect::new(0.0, (offset / 2) as f32 * self.0, 1.0, self.0)
    }
    fn offset_at(&self, [_, y]: [f32; 2]) -> usize {
        (y / self.0).floor().max(0.0) as usize * 2
    }
    fn height(&self) -> f32 {
        2000.0 * self.0
    }
}

#[test]
fn a_layout_that_divides_by_the_line_height_moves_one_line() {
    let text = vec!["a"; 2000].join("\n");
    for height in [0.7, 14.7, 16.1, 19.2, 23.3, 1000.1] {
        let layout = Even(height);
        let mut a = area(&layout, &text, 400.0, 0);
        for line in 1..1999 {
            a.on_key(Modifiers::NONE, KeyCode::Down, &layout);
            assert_eq!(a.edit().caret(), line * 2, "Down {height}");
        }
        for line in (0..1998).rev() {
            a.on_key(Modifiers::NONE, KeyCode::Up, &layout);
            assert_eq!(a.edit().caret(), line * 2, "Up {height}");
        }
    }
}

/// Every caret is the same rectangle, whatever the text.
struct Odd(f32, f32);

impl TextLayout for Odd {
    fn caret(&self, _: usize) -> UiRect {
        UiRect::new(self.0, self.0, self.0, self.1)
    }
    fn offset_at(&self, _: [f32; 2]) -> usize {
        1
    }
    fn height(&self) -> f32 {
        self.1
    }
}

#[test]
fn values_that_are_no_numbers_do_not_panic() {
    let odd = [
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
        f32::MAX,
        -1.0,
        0.0,
    ];
    for y in odd {
        for height in odd {
            for view in odd {
                let layout = Odd(y, height);
                let mut a = area(&layout, "é€\né€", view, 0);
                for key in [
                    KeyCode::Down,
                    KeyCode::Up,
                    KeyCode::PageDown,
                    KeyCode::PageUp,
                ] {
                    a.on_key(Modifiers::NONE, key, &layout);
                    assert!(a.edit().text().is_char_boundary(a.edit().caret()));
                }
            }
        }
    }
}

/// A layout over line tops, with the line found by comparing or by nearest middle.
struct Stack {
    lines: Vec<(f32, f32)>,
    /// What `offset_at` adds to both sides, as a layout does that works in window coordinates.
    origin: f32,
}

impl TextLayout for Stack {
    fn caret(&self, offset: usize) -> UiRect {
        let (top, height) = self.lines[offset / 2];
        UiRect::new(0.0, top, 1.0, height)
    }
    fn offset_at(&self, [_, y]: [f32; 2]) -> usize {
        let y = y + self.origin;
        let below = self.lines.iter().skip(1);
        below.take_while(|l| l.0 + self.origin <= y).count() * 2
    }
    fn height(&self) -> f32 {
        self.lines.last().map_or(0.0, |l| l.0 + l.1)
    }
}

/// Walks `layout` down and up again with `key`s, returning the moves that miss their line.
fn walk(layout: &Stack, view: f32, keys: [KeyCode; 2]) -> Vec<(usize, KeyCode, usize)> {
    let n = layout.lines.len();
    let text = vec!["a"; n].join("\n");
    let mut wrong = Vec::new();
    let mut a = area(layout, &text, view, 0);
    let down = (1..n).map(|l| (l - 1, l, keys[1]));
    let up = (0..n - 1).rev().map(|l| (l + 1, l, keys[0]));
    for (from, to, key) in down.chain(up) {
        a.edit_mut().set_caret(from * 2, false);
        a.text_changed(layout);
        a.on_key(Modifiers::NONE, key, layout);
        if a.edit().caret() != to * 2 {
            wrong.push((from, key, a.edit().caret() / 2));
        }
    }
    wrong
}

/// Tops and heights as three kinds of layout compute them from the same line heights.
fn computed(first: f32, heights: &[f32]) -> [Vec<(f32, f32)>; 3] {
    let mut sum = first;
    let added = heights.iter().map(|&h| {
        sum += h;
        (sum - h, h)
    });
    let added: Vec<_> = added.collect();
    let mut wide = f64::from(first);
    let narrowed = heights.iter().map(|&h| {
        let line = (wide as f32, h);
        wide += f64::from(h);
        line
    });
    let multiplied = (0..heights.len()).map(|i| (first + i as f32 * heights[0], heights[0]));
    [added, narrowed.collect(), multiplied.collect()]
}

#[test]
fn lines_rounded_in_other_ways_are_still_neighbours() {
    let (mut ran, mut wrong) = (0, Vec::new());
    for first in [0.0, 0.1, 13.3, -700.7, 99_999.9, 3.0e6] {
        for k in 0..200 {
            let h = 7.0 + k as f32 * 0.37;
            let heights: Vec<f32> = (0..60).map(|i| h + (i % 7) as f32 * 1.13).collect();
            for (kind, lines) in computed(first, &heights).into_iter().enumerate() {
                let layout = Stack { lines, origin: 0.0 };
                ran += 1;
                let missed = walk(&layout, 400.0, [KeyCode::Up, KeyCode::Down]);
                if let Some(m) = missed.first() {
                    wrong.push((first, h, kind, *m));
                }
            }
        }
    }
    assert_eq!(ran, 6 * 200 * 3);
    assert!(
        wrong.is_empty(),
        "{} miss: {:?}",
        wrong.len(),
        &wrong[..wrong.len().min(4)]
    );
}

#[test]
fn a_layout_that_shifts_the_point_into_window_coordinates_moves_one_line() {
    let (mut ran, mut wrong) = (0, Vec::new());
    for origin in [1.0, 24.0, 500.0, 4000.0] {
        for h in [1.0, 14.7, 20.0, 23.3] {
            let [lines, ..] = computed(0.0, &[h; 40]);
            let layout = Stack { lines, origin };
            ran += 1;
            let missed = walk(&layout, 400.0, [KeyCode::Up, KeyCode::Down]);
            if let Some(m) = missed.first() {
                wrong.push((origin, h, missed.len(), *m));
            }
        }
    }
    assert_eq!(ran, 16);
    assert!(
        wrong.is_empty(),
        "{} miss: {:?}",
        wrong.len(),
        &wrong[..wrong.len().min(4)]
    );
}

#[test]
fn page_keys_move_at_least_one_line_for_any_view_and_heights() {
    let heights = [1.0, 14.7, 20.0, 40.0, 500.0];
    let (mut ran, mut wrong) = (0, Vec::new());
    for view in [
        -1.0,
        0.0,
        1.0,
        14.7,
        30.0,
        39.9,
        40.0,
        41.0,
        400.0,
        f32::NAN,
    ] {
        for i in 0..625 {
            let four = [i, i / 5, i / 25, i / 125].map(|k| heights[k % 5]);
            let [lines, ..] = computed(0.0, &four);
            let layout = Stack { lines, origin: 0.0 };
            for (from, &height) in four.iter().enumerate() {
                for (key, up) in [(KeyCode::PageUp, true), (KeyCode::PageDown, false)] {
                    let mut a = area(&layout, "a\na\na\na", view, from * 2);
                    a.on_key(Modifiers::NONE, key, &layout);
                    let got = a.edit().caret();
                    ran += 1;
                    // At the ends the caret goes to the start or the end of the text.
                    let ok = match (up, from) {
                        (true, 0) => got == 0,
                        (false, 3) => got == 7,
                        // A view lower than the line: the neighbour.
                        _ if view < height || view.is_nan() => {
                            got == if up { from - 1 } else { from + 1 } * 2
                        }
                        // Else the line the view's height away from this line's middle.
                        _ => {
                            let top = layout.caret(from * 2).y;
                            let side = if up { -view } else { view };
                            let line = layout.offset_at([0.0, top + 0.5 * height + side]);
                            if line == from * 2 {
                                got == if up { 0 } else { 7 }
                            } else {
                                got == line
                            }
                        }
                    };
                    if !ok {
                        wrong.push((view, four, from, key, got));
                    }
                }
            }
        }
    }
    assert_eq!(ran, 10 * 625 * 4 * 2);
    assert!(
        wrong.is_empty(),
        "{} miss: {:?}",
        wrong.len(),
        &wrong[..wrong.len().min(4)]
    );
}

#[test]
fn wrapped_and_empty_rows_of_wide_characters_are_neighbours_too() {
    let chars = ['a', 'é', '€', '𝄞'];
    let (mut ran, mut wrong) = (0, Vec::new());
    // Every way for four rows to hold 0 to 3 characters.
    for i in 0..256 {
        let lengths = [i % 4, i / 4 % 4, i / 16 % 4, i / 64];
        let rows: Vec<String> = lengths
            .iter()
            .map(|&n| chars.iter().cycle().skip(n).take(n).collect())
            .collect();
        let text = rows.join("\n");
        let layout = Rows::new(&rows, [50.0, 10.0, 90.0, 20.0]);
        for from in 0..4 {
            for column in 0..=lengths[from] {
                for (key, to) in [
                    (KeyCode::Up, from.wrapping_sub(1)),
                    (KeyCode::Down, from + 1),
                ] {
                    let mut a = area(&layout, &text, 300.0, layout.offset(from, column));
                    a.on_key(Modifiers::NONE, key, &layout);
                    let want = match (to < 4, key) {
                        (true, _) => layout.offset(to, column.min(lengths[to])),
                        (false, KeyCode::Up) => 0,
                        _ => text.len(),
                    };
                    ran += 1;
                    if a.edit().caret() != want {
                        wrong.push((text.clone(), from, column, key, a.edit().caret()));
                    }
                }
            }
        }
    }
    assert_eq!(ran, 256 * 4 * 2 + 4 * (64 * 6) * 2);
    assert!(
        wrong.is_empty(),
        "{} miss: {:?}",
        wrong.len(),
        &wrong[..wrong.len().min(4)]
    );
}

/// Rows of characters 10 px wide: each row's top, height and caret offsets.
struct Rows(Vec<(f32, f32, Vec<usize>)>);

impl Rows {
    fn new(rows: &[String], heights: [f32; 4]) -> Self {
        let (mut top, mut start) = (0.0, 0);
        let rows = rows.iter().zip(heights).map(|(row, h)| {
            let mut offsets: Vec<usize> = row.char_indices().map(|(i, _)| start + i).collect();
            offsets.push(start + row.len());
            let line = (top, h, offsets);
            top += h;
            start += row.len() + 1;
            line
        });
        Self(rows.collect())
    }
    fn offset(&self, row: usize, column: usize) -> usize {
        self.0[row].2[column]
    }
}

impl TextLayout for Rows {
    fn caret(&self, offset: usize) -> UiRect {
        for (top, height, offsets) in &self.0 {
            if let Some(c) = offsets.iter().position(|&o| o == offset) {
                return UiRect::new(c as f32 * 10.0, *top, 1.0, *height);
            }
        }
        panic!("no caret at offset {offset}");
    }
    fn offset_at(&self, [x, y]: [f32; 2]) -> usize {
        let row = self.0.iter().skip(1).take_while(|r| r.0 <= y).count();
        let offsets = &self.0[row].2;
        offsets[((x / 10.0).round().max(0.0) as usize).min(offsets.len() - 1)]
    }
    fn height(&self) -> f32 {
        self.0.last().map_or(0.0, |r| r.0 + r.1)
    }
}
