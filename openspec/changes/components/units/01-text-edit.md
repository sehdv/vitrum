Goal: Edit a line of text with caret, selection and clipboard text
Owns: src/text_edit.rs, tests/selfcheck_text_edit.rs
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-components
Read first: openspec/changes/components/design.md and specs/components/spec.md.
Pattern to follow: src/components/select.rs and src/components/tab_strip.rs (struct, new, on_pointer, on_key, step, lens getters), Spring1D, UiRect.
Do not touch: committed selfcheck_ tests, other production files. In src/components/mod.rs (and src/lib.rs where the unit says so) add only your own lines; other builders do the same.
Stop rule: report a wrong or unclear spec instead of guessing.

## Produces (module text_edit, re-exported at the root)
- `TextEdit::new(text: &str, max_chars: usize, multiline: bool)`
- `text() -> &str`, `set_text(&str)`, `caret() -> usize`, `selection() -> Range<usize>` (byte offsets, always on grapheme borders as far as the rule below knows them), `selected() -> &str`
- `set_caret(offset, extend: bool)`, `select_all()`, `select_word_at(offset)`
- `insert(&str) -> bool`: replaces the selection. This is also paste and the end of an IME composition.
- `cut() -> Option<String>`, `copy() -> Option<String>`: the app moves the text to and from the clipboard.
- `on_key(&mut self, Modifiers, KeyCode) -> TextEvent` with Unchanged, Moved, Edited.
- `undo() -> bool`, `redo() -> bool`: at most 100 steps; typed characters in a row are one step until the caret moves.

## Behaviour
- Left, Right, Home, End move; with Shift they extend; with Ctrl, Left and Right go by words, Home and End to the ends of the text. Without Shift a move first collapses a selection to the side it moves to.
- Backspace and Delete remove the selection or one unit; with Ctrl one word. Ctrl+A selects all, Ctrl+Z and Ctrl+Y undo and redo. Ctrl+X, C and V return Unchanged: the app calls cut, copy and insert.
- One unit = a char plus following combining marks (U+0300 to U+036F, U+1AB0 to U+1AFF, U+20D0 to U+20FF), variation selectors, emoji skin tones and anything joined by U+200D. No new dependency. Mark it as a shortcut in the code: flags and Indic clusters are not covered.
- Control characters are dropped on insert. \n is kept only when multiline; \r\n and \r become \n; in a single line each becomes a space.
- max_chars counts chars. An insert that would go over is cut at a unit border, never refused as a whole.
- A key it does not use, Tab, Escape, and Enter in a single line give Unchanged. Enter in multiline inserts \n.

## Tests the lead insists on
- A naive model (Vec of units, caret, anchor) against random key and insert sequences with accents, emoji families and newlines: same text, caret and selection, offsets always valid char borders.
- Undo back to the start and redo to the end gives the same texts.

Check: `cargo test -p vitrum --test selfcheck_text_edit`
Expected size: about 250 lines plus tests.
