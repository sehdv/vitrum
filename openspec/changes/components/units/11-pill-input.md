Goal: Give the pill input caret, selection and undo
Owns: src/components/pill_input.rs, tests/selfcheck_pill_input.rs
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-components
Read first: openspec/changes/components/design.md and specs/components/spec.md.
Pattern to follow: src/components/select.rs and src/components/tab_strip.rs (struct, new, on_pointer, on_key, step, lens getters), Spring1D, UiRect.
Do not touch: committed selfcheck_ tests, other production files. In src/components/mod.rs (and src/lib.rs where the unit says so) add only your own lines; other builders do the same.
Stop rule: report a wrong or unclear spec instead of guessing.

Uses TextEdit (unit 01): read its real API first.

## Behaviour
- The text of GlassPillInput lives in a TextEdit. new, on_pointer, set_focused, push_char, backspace, step, caret_visible, text and lens keep their signatures and results; every existing test stays green. push_char and backspace now act at the caret, which is at the end unless moved.
- New: `edit() -> &TextEdit`, `insert(&str) -> bool`, `cut()`, `copy()`, `on_key(Modifiers, KeyCode) -> TextEvent`. Without focus on_key and insert do nothing.
- The caret shows at once after a move or edit.

Check: `cargo test -p vitrum --test selfcheck_pill_input` and `cargo test -p vitrum --lib components::pill_input`
Expected size: about 50 lines plus tests.
