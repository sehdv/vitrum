Goal: Operate the switch by keyboard
Owns: src/components/switch.rs, tests/selfcheck_key_switch.rs
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-keyboard
Read first: openspec/changes/keyboard/design.md.
Do not touch: committed selfcheck_ tests, other production files. In src/lib.rs and ci.yml other builders may add lines at the same time: insert only yours.
Stop rule: report a wrong or unclear spec instead of guessing.

## Interfaces (produces)
`pub fn on_key(&mut self, key: KeyCode)` with the return type of on_pointer, unless stated below. KeyCode is in src/keybind.rs.

## Keys
Space, Enter: toggle (two options) or next option with wrapping (more); Left, Up: previous; Right, Down: next, without wrapping; Home, End: first, last. on_key returns Option<bool> as on_pointer, on_key_multi returns Option<usize> as on_pointer_multi.

## Behaviour
- A key acts through the same functions as the pointer (setters, springs, events), so state, animation and return value are those of the matching pointer action.
- A value already at its end: nothing changes and the "nothing happened" value is returned. Every other key: the same.
- Pointer behaviour stays as it is. An empty control (no items) never panics.
- If the table asks for something this control cannot do, say so in your test spec and propose the nearest thing it can.

Check: `cargo test -p vitrum --test selfcheck_key_switch` and `cargo test -p vitrum --lib components::switch`.
Expected size: 15 to 40 lines plus a table test.
