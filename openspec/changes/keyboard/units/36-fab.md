Goal: Operate the fab by keyboard
Owns: src/components/fab.rs, tests/selfcheck_key_fab.rs
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-keyboard
Read first: openspec/changes/keyboard/design.md.
Do not touch: committed selfcheck_ tests, other production files. In src/lib.rs and ci.yml other builders may add lines at the same time: insert only yours.
Stop rule: report a wrong or unclear spec instead of guessing.

## Interfaces (produces)
`pub fn on_key(&mut self, key: KeyCode)` with the return type of on_pointer, unless stated below. KeyCode is in src/keybind.rs.

## Keys
Collapsed: Enter, Space: expand. Expanded: Up, Down: move a highlighted action, wrapping; Home, End; Enter, Space: as a click on it; Escape: collapse. Offer pub fn highlighted(&self) -> Option<usize>, None while collapsed.

## Behaviour
- A key acts through the same functions as the pointer (setters, springs, events), so state, animation and return value are those of the matching pointer action.
- A value already at its end: nothing changes and the "nothing happened" value is returned. Every other key: the same.
- Pointer behaviour stays as it is. An empty control (no items) never panics.
- If the table asks for something this control cannot do, say so in your test spec and propose the nearest thing it can.

Check: `cargo test -p vitrum --test selfcheck_key_fab` and `cargo test -p vitrum --lib components::fab`.
Expected size: 15 to 40 lines plus a table test.
