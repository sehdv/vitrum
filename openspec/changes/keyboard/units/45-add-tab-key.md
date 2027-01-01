Goal: the Insert key asks the tab strip for a new tab, as a press on its + button does.
Owns: src/components/tab_strip.rs, tests/selfcheck_add_tab_key.rs
Callers: src/keybind.rs
Proofread: no

Fault: `on_pointer` returns `TabStripEvent::AddRequested`; `on_key` never does.

Behaviour:
- New last variant `KeyCode::Insert` in src/keybind.rs, with a doc comment like those beside it. Nothing else changes there.
- `GlassTabStrip::on_key(KeyCode::Insert)` returns `Some(TabStripEvent::AddRequested)` at any number of tabs and changes nothing in the strip, exactly like the + button. Delete, which closes the tab, is its counterpart.
- All other keys keep their results. Name the key in the doc comment of `on_key`.

Tests: strips of several widths, tab counts and active tabs; same event and same state and lens as the + button; the keys beside it are unchanged.
Size: about 5 lines of code.

Worktree: `C:/Users/vsehd/github/vitrum-wt/feat-keyboard`. Two other builders work here on other files; touch only yours.
Check: `cargo test -p vitrum --test selfcheck_add_tab_key --test selfcheck_key_tab_strip --test falsifier_pr24_r1_keyboard tab`. Run nothing wider.
Do not touch: `tests/falsifier_pr24_r1_keyboard.rs` and committed `selfcheck_` files, also not when one fails: report it. Do not commit.
Stop rule: report a wrong or unclear spec instead of guessing.
In the last file only the tests with `tab` in their name belong to this unit.
