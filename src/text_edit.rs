//! One line or block of editable text: caret, selection and undo.

use std::ops::Range;

use crate::keybind::{KeyCode, Modifiers};

const MAX_UNDO: usize = 100;
const ZWJ: char = '\u{200D}';

/// What a key did to a [\`TextEdit\`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextEvent {
    /// Nothing changed, so the app may use the key itself.
    Unchanged,
    /// The caret or the selection changed.
    Moved,
    /// The text changed.
    Edited,
}

#[derive(Debug, Clone)]
struct State {
    text: String,
    caret: usize,
    anchor: usize,
}

/// Editable text with a caret, a selection and undo. All offsets are bytes on unit borders.
///
/// Text reaches it by two ways. Keyboard characters go to [\`Self::type_char\`], from the
/// app's \`WM_CHAR\`, because only the app knows the keyboard layout; [\`Self::on_key\`]
/// never inserts them. Paste and finished IME compositions go to [\`Self::insert\`].
///
/// shortcut: a unit is a char with its marks, variation selectors, skin tones and
/// U+200D joins. Flags and Indic clusters are not covered; use full grapheme
/// segmentation when they are needed.
#[derive(Debug, Clone)]
pub struct TextEdit {
    state: State,
    max_chars: usize,
    multiline: bool,
    undo: Vec<State>,
    redo: Vec<State>,
    /// The last change was typing and the caret has not moved since.
    typing: bool,
}

impl TextEdit {
    /// Holds \`text\`, filtered and cut like an insert, with the caret at the end.
    #[must_use]
    pub fn new(text: &str, max_chars: usize, multiline: bool) -> Self {
        let text = fit(&clean(text, multiline), max_chars);
        let end = text.len();
        Self {
            state: State {
                text,
                caret: end,
                anchor: end,
            },
            max_chars,
            multiline,
            undo: Vec::new(),
            redo: Vec::new(),
            typing: false,
        }
    }

    #[must_use]
    pub fn text(&self) -> &str {
        &self.state.text
    }

    /// Replaces the whole text and forgets the undo history.
    pub fn set_text(&mut self, text: &str) {
        *self = Self::new(text, self.max_chars, self.multiline);
    }

    #[must_use]
    pub fn caret(&self) -> usize {
        self.state.caret
    }

    /// The selected range, empty at the caret when nothing is selected.
    #[must_use]
    pub fn selection(&self) -> Range<usize> {
        let State { caret, anchor, .. } = self.state;
        caret.min(anchor)..caret.max(anchor)
    }

    #[must_use]
    pub fn selected(&self) -> &str {
        &self.state.text[self.selection()]
    }

    /// Puts the caret at \`offset\`, keeping the other end of the selection if \`extend\`.
    pub fn set_caret(&mut self, offset: usize, extend: bool) {
        let caret = self.border_at_or_before(offset);
        let anchor = if extend { self.state.anchor } else { caret };
        self.select(anchor, caret);
    }

    pub fn select_all(&mut self) {
        self.select(0, self.state.text.len());
    }

    /// Selects the run of letters, punctuation or spaces at \`offset\` (double-click).
    pub fn select_word_at(&mut self, offset: usize) {
        let at = self.border_at_or_before(offset);
        let text = &self.state.text;
        let in_line = |i: &usize| text[*i..].chars().next().is_some_and(|c| c != '\n');
        let previous = (at > 0).then(|| self.previous(at));
        let Some(unit) = Some(at).filter(in_line).or(previous.filter(in_line)) else {
            self.select(at, at);
            return;
        };
        let class = self.class(unit);
        let (mut start, mut end) = (unit, self.next(unit));
        while start > 0 && self.class(self.previous(start)) == class {
            start = self.previous(start);
        }
        while end < text.len() && self.class(end) == class {
            end = self.next(end);
        }
        self.select(start, end);
    }

    /// Replaces the selection: paste and the end of an IME composition. One undo step.
    /// Text over the limit is cut at a unit border. Returns \`false\`, changing nothing,
    /// when no text is left to insert.
    pub fn insert(&mut self, text: &str) -> bool {
        self.put(text, false)
    }

    /// Inserts a typed character. Characters typed in a row are one undo step.
    /// Control characters, such as the \`\r\` Windows sends for Enter, are dropped.
    pub fn type_char(&mut self, c: char) -> bool {
        !c.is_control() && self.put(c.encode_utf8(&mut [0; 4]), true)
    }

    /// Returns the selection for the clipboard and removes it.
    pub fn cut(&mut self) -> Option<String> {
        let cut = self.copy()?;
        self.replace(self.selection(), "", false);
        Some(cut)
    }

    /// Returns the selection for the clipboard.
    #[must_use]
    pub fn copy(&self) -> Option<String> {
        Some(self.selected().to_owned()).filter(|s| !s.is_empty())
    }

    /// Handles movement, deletion, Enter in multiline text and Ctrl+A, Z and Y.
    /// Characters and Space are [\`TextEvent::Unchanged\`]: see [\`Self::type_char\`].
    /// So are Ctrl+X, C and V: the app calls [\`Self::cut\`], [\`Self::copy\`] and
    /// [\`Self::insert\`].
    pub fn on_key(&mut self, mods: Modifiers, key: KeyCode) -> TextEvent {
        use KeyCode::{Backspace, Char, Delete, End, Enter, Home, Left, Right};
        if mods.alt || mods.meta {
            return TextEvent::Unchanged;
        }
        let edited = |done| {
            if done {
                TextEvent::Edited
            } else {
                TextEvent::Unchanged
            }
        };
        match key {
            Left | Right | Home | End => self.go(mods, key),
            Backspace | Delete => {
                let mut range = self.selection();
                if range.is_empty() {
                    let at = self.state.caret;
                    match (key, mods.ctrl) {
                        (Backspace, false) if at > 0 => range.start = self.previous(at),
                        (Backspace, true) => range.start = self.word_left(at),
                        (Delete, false) if at < self.text().len() => range.end = self.next(at),
                        (Delete, true) => range.end = self.word_right(at),
                        _ => {}
                    }
                }
                let some = !range.is_empty();
                if some {
                    self.replace(range, "", false);
                }
                edited(some)
            }
            Enter if self.multiline && !mods.ctrl => edited(self.put("\n", true)),
            Char(c) if mods.ctrl && !mods.shift => match c.to_ascii_lowercase() {
                'a' => {
                    let moved = self.select(0, self.text().len());
                    if moved {
                        TextEvent::Moved
                    } else {
                        TextEvent::Unchanged
                    }
                }
                'z' => edited(self.undo()),
                'y' => edited(self.redo()),
                _ => TextEvent::Unchanged,
            },
            _ => TextEvent::Unchanged,
        }
    }

    pub fn undo(&mut self) -> bool {
        let Some(state) = self.undo.pop() else {
            return false;
        };
        self.redo.push(std::mem::replace(&mut self.state, state));
        self.typing = false;
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(state) = self.redo.pop() else {
            return false;
        };
        self.undo.push(std::mem::replace(&mut self.state, state));
        self.typing = false;
        true
    }

    fn go(&mut self, mods: Modifiers, key: KeyCode) -> TextEvent {
        let left = matches!(key, KeyCode::Left | KeyCode::Home);
        let range = self.selection();
        let collapses = !mods.shift && !range.is_empty();
        let from = match (collapses, left) {
            (false, _) => self.state.caret,
            (true, true) => range.start,
            (true, false) => range.end,
        };
        let text = self.text();
        let to = match (key, mods.ctrl) {
            (KeyCode::Left | KeyCode::Right, false) if collapses => from,
            (KeyCode::Left, false) if from > 0 => self.previous(from),
            (KeyCode::Right, false) if from < text.len() => self.next(from),
            (KeyCode::Left, true) => self.word_left(from),
            (KeyCode::Right, true) => self.word_right(from),
            (KeyCode::Home, false) => text[..from].rfind('\n').map_or(0, |i| i + 1),
            (KeyCode::End, false) => text[from..].find('\n').map_or(text.len(), |i| from + i),
            (KeyCode::Home, true) => 0,
            (KeyCode::End, true) => text.len(),
            _ => from,
        };
        let anchor = if mods.shift { self.state.anchor } else { to };
        if self.select(anchor, to) {
            TextEvent::Moved
        } else {
            TextEvent::Unchanged
        }
    }

    fn select(&mut self, anchor: usize, caret: usize) -> bool {
        let changed = (anchor, caret) != (self.state.anchor, self.state.caret);
        if changed {
            (self.state.anchor, self.state.caret) = (anchor, caret);
            self.typing = false;
        }
        changed
    }

    fn put(&mut self, text: &str, typed: bool) -> bool {
        let range = self.selection();
        let kept = self.text().chars().count() - self.selected().chars().count();
        let text = fit(
            &clean(text, self.multiline),
            self.max_chars.saturating_sub(kept),
        );
        if text.is_empty() {
            return false;
        }
        self.replace(range, &text, typed);
        true
    }

    /// The one place that changes the text, so every change can be undone.
    fn replace(&mut self, range: Range<usize>, with: &str, typed: bool) {
        if !(typed && self.typing) {
            if self.undo.len() == MAX_UNDO {
                self.undo.remove(0);
            }
            self.undo.push(self.state.clone());
        }
        self.redo.clear();
        self.typing = typed;
        let mut caret = range.start + with.len();
        self.state.text.replace_range(range, with);
        // The new neighbors may have merged into one unit.
        while !is_border(&self.state.text, caret) {
            caret += 1;
        }
        (self.state.caret, self.state.anchor) = (caret, caret);
    }

    fn border_at_or_before(&self, offset: usize) -> usize {
        let mut at = offset.min(self.text().len());
        while !is_border(self.text(), at) {
            at -= 1;
        }
        at
    }

    /// The border before \`at\`, which must be above 0.
    fn previous(&self, at: usize) -> usize {
        self.border_at_or_before(at - 1)
    }

    /// The border after \`at\`, which must be below the length.
    fn next(&self, at: usize) -> usize {
        let mut at = at + 1;
        while !is_border(self.text(), at) {
            at += 1;
        }
        at
    }

    /// The kind of the unit that starts at \`at\`.
    fn class(&self, at: usize) -> Class {
        match self.text()[at..].chars().next() {
            Some('\n') => Class::Newline,
            Some(c) if c.is_whitespace() => Class::Space,
            Some(c) if c.is_alphanumeric() || c == '_' => Class::Word,
            _ => Class::Other,
        }
    }

    /// The start of the word before \`at\`.
    fn word_left(&self, mut at: usize) -> usize {
        while at > 0 && self.class(self.previous(at)) == Class::Space {
            at = self.previous(at);
        }
        if at == 0 {
            return 0;
        }
        at = self.previous(at);
        let class = self.class(at);
        while class != Class::Newline && at > 0 && self.class(self.previous(at)) == class {
            at = self.previous(at);
        }
        at
    }

    /// The start of the word after \`at\`.
    fn word_right(&self, mut at: usize) -> usize {
        let len = self.text().len();
        if at == len {
            return len;
        }
        let class = self.class(at);
        at = self.next(at);
        while class != Class::Newline && at < len && self.class(at) == class {
            at = self.next(at);
        }
        while at < len && self.class(at) == Class::Space {
            at = self.next(at);
        }
        at
    }
}

#[derive(PartialEq, Clone, Copy)]
enum Class {
    Word,
    Space,
    Newline,
    Other,
}

/// Whether a unit starts or ends at byte \`at\`.
fn is_border(text: &str, at: usize) -> bool {
    if !text.is_char_boundary(at) {
        return false;
    }
    let before = text[..at].chars().next_back();
    let after = text[at..].chars().next();
    let (Some(before), Some(after)) = (before, after) else {
        return true;
    };
    before == '\n'
        || after == '\n'
        || !(before == ZWJ
            || matches!(after, ZWJ
                | '\u{300}'..='\u{36F}'
                | '\u{1AB0}'..='\u{1AFF}'
                | '\u{20D0}'..='\u{20FF}'
                | '\u{FE00}'..='\u{FE0F}'
                | '\u{E0100}'..='\u{E01EF}'
                | '\u{1F3FB}'..='\u{1F3FF}'))
}

/// Drops control characters and normalizes line ends.
fn clean(text: &str, multiline: bool) -> String {
    text.replace("\r\n", "\n")
        .chars()
        .map(|c| match c {
            '\r' | '\n' if multiline => '\n',
            '\r' | '\n' => ' ',
            c => c,
        })
        .filter(|&c| c == '\n' || !c.is_control())
        .collect()
}

/// The longest run of whole units with at most \`max_chars\` chars.
fn fit(text: &str, max_chars: usize) -> String {
    let mut end = text
        .char_indices()
        .nth(max_chars)
        .map_or(text.len(), |(i, _)| i);
    while !is_border(text, end) {
        end -= 1;
    }
    text[..end].to_owned()
}
