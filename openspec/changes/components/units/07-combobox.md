Goal: Pick from a list by typing
Owns: src/components/combobox.rs, tests/selfcheck_combobox.rs
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-components
Read first: openspec/changes/components/design.md and specs/components/spec.md.
Pattern to follow: src/components/select.rs and src/components/tab_strip.rs (struct, new, on_pointer, on_key, step, lens getters), Spring1D, UiRect.
Do not touch: committed selfcheck_ tests, other production files. In src/components/mod.rs (and src/lib.rs where the unit says so) add only your own lines; other builders do the same.
Stop rule: report a wrong or unclear spec instead of guessing.

Uses TextEdit (src/text_edit.rs, unit 01): read its real API first.

## Produces
- `GlassCombobox::new(bounds: UiRect, options: Vec<String>, row_height: f32, max_rows: usize)`
- `edit() -> &TextEdit`, `type_char`, `insert` as in TextEdit, `on_key(Modifiers, KeyCode) -> Option<usize>`, `on_pointer(PointerEvent) -> Option<usize>`: the option chosen, as an index into the full list.
- `matches() -> &[usize]`, `visible_rows() -> Range<usize>` (into matches), `row_bounds(i) -> UiRect`, `highlighted() -> Option<usize>`, `is_open()`, `value() -> Option<usize>`, `set_options(Vec<String>)`, `step(dt)`, `lenses()` (field, panel, highlight).

## Behaviour
- Typing opens the list and filters it, ignoring case: options that start with the text first, then those that contain it, each group in list order. Empty text matches all.
- Down and Up open the list or move the highlight and wrap; PageUp and PageDown go one screen of rows; Enter chooses the highlighted option, puts its text into the field and closes; Escape closes, a second Escape empties the field; Home and End stay with the text.
- Without a highlight, Enter chooses only an option that equals the text apart from case, else nothing.
- The highlighted row is always visible. The matches are computed when the text or the options change, never in step or lenses.
- Clicking the field opens the list, clicking a row chooses it, a press elsewhere closes and keeps the text.
- 100000 options: typing stays under 20 ms in a release build; mark a shortcut if a simple scan is used.

Check: `cargo test -p vitrum --test selfcheck_combobox`
Expected size: about 250 lines plus tests.
