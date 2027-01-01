Goal: Operate the accordion by keyboard
Owns: src/components/accordion.rs, tests/selfcheck_key_accordion.rs
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-keyboard
Read first: openspec/changes/keyboard/design.md.
Do not touch: committed selfcheck_ tests, other production files. In src/lib.rs and ci.yml other builders may add lines at the same time: insert only yours.
Stop rule: report a wrong or unclear spec instead of guessing.

## Interfaces (produces)
`pub fn on_key(&mut self, key: KeyCode)` with the return type of on_pointer, unless stated below. KeyCode is in src/keybind.rs.

## Keys
Up, Down: move a highlighted row, wrapping; Home, End; Space, Enter: toggle it. The highlight starts at the row last toggled, else the first. Returns as on_pointer when a row was toggled. Offer pub fn highlighted(&self) -> usize.

## Behaviour
- A key acts through the same functions as the pointer (setters, springs, events), so state, animation and return value are those of the matching pointer action.
- A value already at its end: nothing changes and the "nothing happened" value is returned. Every other key: the same.
- Pointer behaviour stays as it is. An empty control (no items) never panics.
- If the table asks for something this control cannot do, say so in your test spec and propose the nearest thing it can.

Check: `cargo test -p vitrum --test selfcheck_key_accordion` and `cargo test -p vitrum --lib components::accordion`.
Expected size: 15 to 40 lines plus a table test.
