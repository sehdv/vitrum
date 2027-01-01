//! Liquid-glass table: rows and columns with sorting, selection and resizable columns.

use std::collections::BTreeSet;
use std::ops::Range;

use crate::components::{GlassScrollArea, PointerEvent, UiRect, finite_or};
use crate::lens::LensSpec;
use crate::{KeyCode, Modifiers};

const MIN_COLUMN: f32 = 24.0;
const MAX_SIZE: f32 = 1e6;
/// Distance to each side of a column's right edge that drags it.
const GRAB: f32 = 4.0;
/// Seconds within which a second press on a row opens it.
const DOUBLE_PRESS: f32 = 0.5;
const ROW_RADIUS: f32 = 8.0;

/// What an input did to a [`GlassTable`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TableEvent {
    Nothing,
    SelectionChanged,
    /// The app reorders its rows as [`GlassTable::sort`] says.
    SortChanged,
    ColumnResized(usize),
    Opened(usize),
}

#[derive(Debug, Clone, Copy)]
struct Resize {
    column: usize,
    /// Width and pointer position at the press.
    width: f32,
    x: f32,
}

/// A table with a header above a scrolling body. It holds no data: the app owns the rows and
/// their order, and draws them at [`row_bounds`](Self::row_bounds) and
/// [`column_bounds`](Self::column_bounds).
///
/// Selection is by row index, as in Explorer. A change that replaces a large selection, such as
/// a press after Ctrl+A or a long Shift range, takes time proportional to its size; nothing
/// else grows with the number of rows.
#[derive(Debug, Clone)]
pub struct GlassTable {
    bounds: UiRect,
    columns: Vec<f32>,
    rows: usize,
    row_height: f32,
    header_height: f32,
    /// Scrolls the body below the header.
    area: GlassScrollArea,
    selected: BTreeSet<usize>,
    focused: Option<usize>,
    /// Row from which Shift selects.
    anchor: Option<usize>,
    sort: Option<(usize, bool)>,
    resize: Option<Resize>,
    /// Row of the last plain press and the seconds since it.
    pressed: Option<(usize, f32)>,
}

impl GlassTable {
    /// A table at `bounds`, header included, with a column of each width, at least 24 px.
    #[must_use]
    pub fn new(
        bounds: UiRect,
        columns: Vec<f32>,
        rows: usize,
        row_height: f32,
        header_height: f32,
    ) -> Self {
        let bounds = UiRect::new(bounds.x, bounds.y, bounds.width, bounds.height);
        let header_height = finite_or(header_height, 0.0).clamp(0.0, bounds.height);
        let body = UiRect::new(
            bounds.x,
            bounds.y + header_height,
            bounds.width,
            bounds.height - header_height,
        );
        let mut table = Self {
            bounds,
            columns: columns
                .into_iter()
                .map(|w| finite_or(w, MIN_COLUMN).clamp(MIN_COLUMN, MAX_SIZE))
                .collect(),
            rows,
            row_height: finite_or(row_height, 1.0).clamp(1.0, MAX_SIZE),
            header_height,
            area: GlassScrollArea::new(body, [0.0; 2]),
            selected: BTreeSet::new(),
            focused: None,
            anchor: None,
            sort: None,
            resize: None,
            pressed: None,
        };
        table.resize_content();
        table
    }

    /// Changes the number of rows. Selected rows that no longer exist are dropped.
    pub fn set_rows(&mut self, rows: usize) {
        self.rows = rows;
        self.selected.split_off(&rows);
        let last = rows.checked_sub(1);
        self.focused = self.focused.and_then(|row| Some(row.min(last?)));
        self.anchor = self.anchor.and_then(|row| Some(row.min(last?)));
        self.pressed = self.pressed.filter(|&(row, _)| row < rows);
        self.resize_content();
    }

    /// The rows that show, also partly.
    #[must_use]
    pub fn visible_rows(&self) -> Range<usize> {
        let view = self.area.visible();
        if view.height <= 0.0 {
            return 0..0;
        }
        // In f64: far down, an f32 cannot hold the offset plus the height.
        let [top, height, row] =
            [self.area.offset()[1], view.height, self.row_height].map(f64::from);
        let first = (top / row).floor().max(0.0) as usize;
        let end = ((top + height) / row).ceil().max(0.0) as usize;
        let end = end.min(self.rows);
        first.min(end)..end
    }

    /// Where row `i` is, as wide as the table; it may be outside the body.
    #[must_use]
    pub fn row_bounds(&self, i: usize) -> UiRect {
        UiRect::new(
            self.bounds.x,
            self.bounds.y + self.header_height + i as f32 * self.row_height - self.area.offset()[1],
            self.bounds.width,
            self.row_height,
        )
    }

    /// Where column `c` is, header and body; it may be outside the table. Without such a column
    /// the width is 0.
    #[must_use]
    pub fn column_bounds(&self, c: usize) -> UiRect {
        let before: f32 = self.columns.iter().take(c).sum();
        UiRect::new(
            self.bounds.x + before - self.area.offset()[0],
            self.bounds.y,
            self.columns.get(c).copied().unwrap_or(0.0),
            self.bounds.height,
        )
    }

    /// How many rows there are, also those out of view.
    #[must_use]
    pub fn rows(&self) -> usize {
        self.rows
    }

    /// How many columns there are, also those out of view.
    #[must_use]
    pub fn columns(&self) -> usize {
        self.columns.len()
    }

    /// The selected rows.
    #[must_use]
    pub fn selected(&self) -> &BTreeSet<usize> {
        &self.selected
    }

    /// The row that the keys move.
    #[must_use]
    pub fn focused(&self) -> Option<usize> {
        self.focused
    }

    /// The column to sort by and whether ascending.
    #[must_use]
    pub fn sort(&self) -> Option<(usize, bool)> {
        self.sort
    }

    /// A header press cycles the sort, a drag on a column's right edge in the header resizes
    /// it, and a press on a row selects, or opens it when it is the second in half a second.
    /// The bars scroll.
    pub fn on_pointer(&mut self, mods: Modifiers, event: PointerEvent) -> TableEvent {
        match event {
            PointerEvent::Down { x, y } => return self.press(mods, x, y),
            PointerEvent::Move { x, .. } => {
                if let Some(resize) = self.resize {
                    return self.drag_column(resize, x);
                }
            }
            PointerEvent::Up { .. } | PointerEvent::Leave => self.resize = None,
        }
        self.area.on_pointer(event);
        TableEvent::Nothing
    }

    /// Arrows, PageUp, PageDown, Home and End move the focus and select; with Shift they extend
    /// the selection, with Ctrl they only move the focus. Ctrl+A selects all, Space toggles the
    /// focused row and Enter opens it.
    pub fn on_key(&mut self, mods: Modifiers, key: KeyCode) -> TableEvent {
        self.pressed = None;
        let Some(last) = self.rows.checked_sub(1) else {
            return TableEvent::Nothing;
        };
        if mods.alt || mods.meta {
            return TableEvent::Nothing;
        }
        let page = ((self.area.visible().height / self.row_height) as usize).max(1);
        let from = self.focused;
        let to = match key {
            KeyCode::Up => from.map_or(0, |row| row.saturating_sub(1)),
            KeyCode::Down => from.map_or(0, |row| row.saturating_add(1).min(last)),
            KeyCode::PageUp => from.map_or(0, |row| row.saturating_sub(page)),
            KeyCode::PageDown => from.map_or(0, |row| row.saturating_add(page).min(last)),
            KeyCode::Home => 0,
            KeyCode::End => last,
            KeyCode::Char('a' | 'A') if mods.ctrl => {
                self.reveal();
                return self.select_range(0, last, false);
            }
            KeyCode::Space | KeyCode::Enter => {
                let Some(row) = from else {
                    return TableEvent::Nothing;
                };
                self.reveal();
                return if key == KeyCode::Enter {
                    TableEvent::Opened(row)
                } else {
                    self.toggle(row)
                };
            }
            _ => return TableEvent::Nothing,
        };
        self.focused = Some(to);
        self.reveal();
        if mods.shift {
            let anchor = *self.anchor.get_or_insert(from.unwrap_or(to));
            self.select_range(anchor, to, mods.ctrl)
        } else if mods.ctrl {
            TableEvent::Nothing
        } else {
            self.anchor = Some(to);
            self.select_range(to, to, false)
        }
    }

    /// Scrolls the body `delta` px further. Returns `false` when nothing can move that way.
    pub fn on_wheel(&mut self, delta: [f32; 2]) -> bool {
        self.area.on_wheel(delta)
    }

    /// Advances by `dt_secs` seconds. Returns `false` when nothing moves, fades or waits for a
    /// second press.
    pub fn step(&mut self, dt_secs: f32) -> bool {
        if dt_secs > 0.0 {
            self.pressed = self
                .pressed
                .map(|(row, age)| (row, age + dt_secs))
                .filter(|&(_, age)| age <= DOUBLE_PRESS);
        }
        self.area.step(dt_secs) | self.pressed.is_some()
    }

    /// The focused row, cut to the body, and the bars.
    #[must_use]
    pub fn lenses(&self) -> Vec<LensSpec> {
        let mut lenses = self.area.lenses();
        if let Some(focused) = self.focused {
            let row = self.row_bounds(focused);
            let body = self.bounds.y + self.header_height;
            let top = row.y.max(body);
            let height = (row.y + row.height).min(self.bounds.y + self.bounds.height) - top;
            if height >= 1.0 && row.width > 0.0 {
                lenses.push(LensSpec {
                    corner_radius: ROW_RADIUS.min(0.5 * height),
                    ..LensSpec::capsule(row.x, top, row.width, height)
                });
            }
        }
        lenses
    }

    fn resize_content(&mut self) {
        let width = self.columns.iter().sum();
        self.area
            .set_content([width, self.rows as f32 * self.row_height]);
    }

    /// Glides the focused row into view, leaving the columns where they are.
    fn reveal(&mut self) {
        if let Some(row) = self.focused {
            self.area.reveal(UiRect {
                // Not finite: that axis stays.
                x: f32::NAN,
                y: row as f32 * self.row_height,
                width: 0.0,
                height: self.row_height,
            });
        }
    }

    fn press(&mut self, mods: Modifiers, x: f32, y: f32) -> TableEvent {
        self.resize = None;
        let pressed = self.pressed.take();
        if self.area.bar_at(x, y) {
            self.area.on_pointer(PointerEvent::Down { x, y });
            return TableEvent::Nothing;
        }
        // Releases a thumb whose own release never came.
        self.area.on_pointer(PointerEvent::Up { x, y });
        // Half open like the rows, so the lower edge never picks a row that does not show.
        if !self.bounds.hit_test(x, y, 0.0) || y >= self.bounds.y + self.bounds.height {
            return TableEvent::Nothing;
        }
        let below_header = y - self.bounds.y - self.header_height;
        if below_header < 0.0 {
            return self.press_header(x);
        }
        let at = (below_header + self.area.offset()[1]) / self.row_height;
        // Negative while the body is pulled down past its start.
        if at < 0.0 || at as usize >= self.rows {
            return if mods.shift || mods.ctrl || self.selected.is_empty() {
                TableEvent::Nothing
            } else {
                self.selected.clear();
                TableEvent::SelectionChanged
            };
        }
        let row = at as usize;
        let from = self.focused.replace(row);
        if mods.shift {
            let anchor = *self.anchor.get_or_insert(from.unwrap_or(row));
            self.select_range(anchor, row, mods.ctrl)
        } else if mods.ctrl {
            self.toggle(row)
        } else if pressed.is_some_and(|(last, _)| last == row) {
            TableEvent::Opened(row)
        } else {
            self.anchor = Some(row);
            self.pressed = Some((row, 0.0));
            self.select_range(row, row, false)
        }
    }

    fn press_header(&mut self, x: f32) -> TableEvent {
        let mut left = self.bounds.x - self.area.offset()[0];
        for (column, &width) in self.columns.iter().enumerate() {
            let right = left + width;
            if (x - right).abs() <= GRAB {
                self.resize = Some(Resize { column, width, x });
                return TableEvent::Nothing;
            }
            if x >= left && x < right {
                self.sort = match self.sort {
                    Some((c, true)) if c == column => Some((column, false)),
                    Some((c, false)) if c == column => None,
                    _ => Some((column, true)),
                };
                return TableEvent::SortChanged;
            }
            left = right;
        }
        TableEvent::Nothing
    }

    fn drag_column(&mut self, resize: Resize, x: f32) -> TableEvent {
        let width = resize.width + x - resize.x;
        let column = &mut self.columns[resize.column];
        let width = finite_or(width, *column).clamp(MIN_COLUMN, MAX_SIZE);
        if width == *column {
            return TableEvent::Nothing;
        }
        *column = width;
        self.resize_content();
        TableEvent::ColumnResized(resize.column)
    }

    fn toggle(&mut self, row: usize) -> TableEvent {
        self.anchor = Some(row);
        if !self.selected.remove(&row) {
            self.selected.insert(row);
        }
        TableEvent::SelectionChanged
    }

    /// Selects the rows from `a` to `b`, instead of the selection or in `add`ition to it.
    fn select_range(&mut self, a: usize, b: usize, add: bool) -> TableEvent {
        let (low, high) = (a.min(b), a.max(b));
        let changed = if add {
            let before = self.selected.len();
            self.selected.extend(low..=high);
            self.selected.len() != before
        } else {
            // Distinct rows with these ends and this count are exactly the range.
            let same = self.selected.len() == high - low + 1
                && self.selected.first() == Some(&low)
                && self.selected.last() == Some(&high);
            if !same {
                self.selected = (low..=high).collect();
            }
            !same
        };
        if changed {
            TableEvent::SelectionChanged
        } else {
            TableEvent::Nothing
        }
    }
}
