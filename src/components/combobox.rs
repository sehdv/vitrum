//! Liquid-glass combobox: pick from a list by typing.

use std::ops::Range;

use crate::components::{PointerEvent, UiRect, finite_or};
use crate::lens::LensSpec;
use crate::spring::SpringRect;
use crate::{KeyCode, Modifiers, TextEdit, TextEvent};

/// Space between the field and the panel.
const GAP: f32 = 4.0;
const ROW_HEIGHT: f32 = 28.0;
const MAX_RADIUS: f32 = 12.0;

/// A text field with a list of options below it, filtered by the text.
#[derive(Debug, Clone)]
pub struct GlassCombobox {
    bounds: UiRect,
    row_height: f32,
    max_rows: usize,
    options: Vec<String>,
    /// The options folded by [`fold`], so that typing does not fold them again.
    folded: Vec<String>,
    edit: TextEdit,
    /// Indices into `options`, in the order shown.
    matches: Vec<usize>,
    open: bool,
    /// Position in `matches`.
    highlighted: Option<usize>,
    /// Position in `matches` of the top row.
    first: usize,
    value: Option<usize>,
    highlight: Option<SpringRect>,
    /// Point of the last move or press since the pointer entered.
    pointer: Option<[f32; 2]>,
}

impl GlassCombobox {
    /// Creates an empty, closed field at `bounds`. The panel opens below it and
    /// shows at most `max_rows` (at least 1) rows of `row_height`.
    #[must_use]
    pub fn new(bounds: UiRect, options: Vec<String>, row_height: f32, max_rows: usize) -> Self {
        let mut combobox = Self {
            bounds: UiRect::new(bounds.x, bounds.y, bounds.width, bounds.height),
            row_height: Some(finite_or(row_height, ROW_HEIGHT))
                .filter(|&h| h > 0.0)
                .unwrap_or(ROW_HEIGHT),
            max_rows: max_rows.max(1),
            options: Vec::new(),
            folded: Vec::new(),
            edit: TextEdit::new("", usize::MAX, false),
            matches: Vec::new(),
            open: false,
            highlighted: None,
            first: 0,
            value: None,
            highlight: None,
            pointer: None,
        };
        combobox.set_options(options);
        combobox
    }

    /// The text, caret and selection of the field.
    #[must_use]
    pub fn edit(&self) -> &TextEdit {
        &self.edit
    }

    /// As [`TextEdit::type_char`]; a change opens the list.
    pub fn type_char(&mut self, c: char) -> bool {
        let typed = self.edit.type_char(c);
        if typed {
            self.edited();
        }
        typed
    }

    /// As [`TextEdit::insert`]; a change opens the list.
    pub fn insert(&mut self, text: &str) -> bool {
        let inserted = self.edit.insert(text);
        if inserted {
            self.edited();
        }
        inserted
    }

    /// As [`TextEdit::cut`]; a change opens the list.
    pub fn cut(&mut self) -> Option<String> {
        let cut = self.edit.cut();
        if cut.is_some() {
            self.edited();
        }
        cut
    }

    /// As [`TextEdit::set_caret`], for the app to call after a click in the text.
    pub fn set_caret(&mut self, offset: usize, extend: bool) {
        self.edit.set_caret(offset, extend);
        self.set_highlight(None);
    }

    /// Down and Up open the list or move the highlight and wrap, PageUp and
    /// PageDown move it by one screen, Enter chooses, Escape closes and then
    /// empties the field. Other keys go to the text. Returns the chosen option
    /// as an index into the full list.
    pub fn on_key(&mut self, mods: Modifiers, key: KeyCode) -> Option<usize> {
        if mods.alt || mods.meta {
            return None;
        }
        let last = self.matches.len().checked_sub(1);
        let at = self.highlighted;
        match key {
            KeyCode::Down | KeyCode::Up => {
                let down = key == KeyCode::Down;
                let at = at.filter(|_| self.open);
                self.open = true;
                self.set_highlight(last.map(|last| match at {
                    Some(at) if down && at < last => at + 1,
                    Some(at) if !down && at > 0 => at - 1,
                    _ if down => 0,
                    _ => last,
                }));
            }
            KeyCode::PageDown | KeyCode::PageUp if self.open => {
                let to = if key == KeyCode::PageDown {
                    at.map_or(self.max_rows - 1, |at| at.saturating_add(self.max_rows))
                } else {
                    at.map_or(0, |at| at.saturating_sub(self.max_rows))
                };
                self.set_highlight(last.map(|last| to.min(last)));
            }
            KeyCode::PageDown | KeyCode::PageUp => {}
            KeyCode::Enter if self.open => {
                let chosen = at.map(|at| self.matches[at]).or_else(|| {
                    let text = fold(self.edit.text());
                    let mut matches = self.matches.iter().copied();
                    matches.find(|&i| self.folded[i] == text)
                });
                if let Some(index) = chosen {
                    self.choose(index);
                }
                return chosen;
            }
            KeyCode::Enter => {}
            KeyCode::Escape if self.open => self.close(),
            KeyCode::Escape => {
                // Deleted rather than reset, so Ctrl+Z brings the text back.
                if !self.edit.text().is_empty() {
                    self.edit.select_all();
                    self.edit.on_key(Modifiers::NONE, KeyCode::Delete);
                    self.filter();
                }
                self.value = None;
            }
            _ => {
                let event = self.edit.on_key(mods, key);
                if event == TextEvent::Edited {
                    self.edited();
                } else if event == TextEvent::Moved
                    || matches!(
                        key,
                        KeyCode::Left | KeyCode::Right | KeyCode::Home | KeyCode::End
                    )
                {
                    self.set_highlight(None);
                }
            }
        }
        None
    }

    /// A press on the field opens the list, on a row chooses it and elsewhere
    /// closes. Moving to another point over a row highlights it. Returns as
    /// [`Self::on_key`] does.
    pub fn on_pointer(&mut self, event: PointerEvent) -> Option<usize> {
        let (x, y) = match event {
            PointerEvent::Down { x, y } | PointerEvent::Move { x, y } => (x, y),
            PointerEvent::Leave => {
                self.pointer = None;
                return None;
            }
            PointerEvent::Up { .. } => return None,
        };
        if !x.is_finite() || !y.is_finite() {
            return None;
        }
        let moved = self.pointer.replace([x, y]) != Some([x, y]);
        let row = self
            .visible_rows()
            .find(|&i| self.row_bounds(i).hit_test(x, y, 0.0));
        if matches!(event, PointerEvent::Move { .. }) {
            // Windows repeats moves, which must not undo what keys did.
            if moved && row.is_some() {
                self.set_highlight(row);
            }
        } else if let Some(row) = row {
            let index = self.matches[row];
            self.choose(index);
            return Some(index);
        } else if self.bounds.hit_test(x, y, 0.5 * self.bounds.height) {
            self.open = true;
        } else {
            self.close();
        }
        None
    }

    /// The options that match the text, as indices into the full list: those
    /// that start with it, then those that contain it, ignoring case.
    #[must_use]
    pub fn matches(&self) -> &[usize] {
        &self.matches
    }

    /// The positions in [`Self::matches`] that the panel shows; empty when closed.
    #[must_use]
    pub fn visible_rows(&self) -> Range<usize> {
        if !self.open {
            return 0..0;
        }
        self.first
            ..self
                .first
                .saturating_add(self.max_rows)
                .min(self.matches.len())
    }

    /// Where the row at position `i` of [`Self::matches`] is; empty when it is
    /// not shown.
    #[must_use]
    pub fn row_bounds(&self, i: usize) -> UiRect {
        let UiRect {
            x,
            y,
            width,
            height,
        } = self.bounds;
        if !self.visible_rows().contains(&i) {
            return UiRect::new(x, y, 0.0, 0.0);
        }
        let top = y + height + GAP + (i - self.first) as f32 * self.row_height;
        UiRect::new(x, top, width, self.row_height)
    }

    /// The highlighted position in [`Self::matches`].
    #[must_use]
    pub fn highlighted(&self) -> Option<usize> {
        self.highlighted
    }

    #[must_use]
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// The chosen option, as an index into the full list, until the text or the
    /// options change.
    #[must_use]
    pub fn value(&self) -> Option<usize> {
        self.value
    }

    /// Replaces the options. The text stays and the list does not open or close.
    pub fn set_options(&mut self, options: Vec<String>) {
        self.folded = options.iter().map(|o| fold(o)).collect();
        self.options = options;
        self.value = None;
        self.filter();
    }

    /// Advances the highlight by `dt_secs`. Returns `true` while it slides.
    pub fn step(&mut self, dt_secs: f32) -> bool {
        self.highlight.as_mut().is_some_and(|h| h.step(dt_secs))
    }

    /// The field, then the panel when it is open with matches, then the highlight.
    #[must_use]
    pub fn lenses(&self) -> Vec<LensSpec> {
        let capsule = |b: UiRect| LensSpec::capsule(b.x, b.y, b.width, b.height);
        let mut lenses = vec![capsule(self.bounds)];
        let rows = self.visible_rows().len();
        if rows > 0 {
            let mut panel = capsule(UiRect::new(
                self.bounds.x,
                self.bounds.y + self.bounds.height + GAP,
                self.bounds.width,
                rows as f32 * self.row_height,
            ));
            panel.corner_radius = panel.corner_radius.min(MAX_RADIUS);
            lenses.push(panel);
        }
        if let Some(h) = self.highlight {
            let mut lens = LensSpec::capsule(h.x.value, h.y.value, h.width.value, h.height.value);
            lens.corner_radius = lens.corner_radius.min(h.radius.value);
            lenses.push(lens);
        }
        lenses
    }

    /// After the user changed the text.
    fn edited(&mut self) {
        self.value = None;
        self.open = true;
        self.filter();
    }

    /// The one place that computes the matches.
    fn filter(&mut self) {
        let text = fold(self.edit.text());
        // shortcut: scans every option on each change; index them when typing
        // in a long list is measured to be slow.
        let mut contain = Vec::new();
        self.matches.clear();
        for (i, option) in self.folded.iter().enumerate() {
            if option.starts_with(&text) {
                self.matches.push(i);
            } else if option.contains(&text) {
                contain.push(i);
            }
        }
        self.matches.append(&mut contain);
        self.first = 0;
        self.set_highlight(None);
    }

    fn choose(&mut self, index: usize) {
        let option = &self.options[index];
        if self.edit.text() != option {
            // Replaced rather than reset, so the typed text is one undo away.
            self.edit.select_all();
            if !self.edit.insert(option) {
                self.edit.on_key(Modifiers::NONE, KeyCode::Delete);
            }
            self.filter();
        }
        self.value = Some(index);
        self.close();
    }

    fn close(&mut self) {
        self.open = false;
        self.first = 0;
        self.set_highlight(None);
    }

    /// Highlights a position, scrolls it into view and aims the lens at it.
    fn set_highlight(&mut self, to: Option<usize>) {
        self.highlighted = to;
        if let Some(at) = to {
            let lowest = (at + 1).saturating_sub(self.max_rows);
            self.first = self.first.clamp(lowest, at);
        }
        let Some(row) = to.map(|at| self.row_bounds(at)) else {
            self.highlight = None;
            return;
        };
        let radius = (0.5 * row.height).min(MAX_RADIUS);
        match &mut self.highlight {
            Some(h) => h.set_target(row.x, row.y, row.width, row.height, radius),
            none => {
                *none = Some(SpringRect::new(
                    row.x, row.y, row.width, row.height, radius, 26.0,
                ));
            }
        }
    }
}

/// Lower case, one char at a time: a whole string would give the Greek sigma
/// another form at the end of a word.
fn fold(text: &str) -> String {
    text.chars().flat_map(char::to_lowercase).collect()
}
