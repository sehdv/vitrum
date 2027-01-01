Goal: Operate the volume hud by keyboard
Owns: src/components/volume_hud.rs, tests/selfcheck_key_volume_hud.rs
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-keyboard
Read first: openspec/changes/keyboard/design.md.
Do not touch: committed selfcheck_ tests, other production files. In src/lib.rs and ci.yml other builders may add lines at the same time: insert only yours.
Stop rule: report a wrong or unclear spec instead of guessing.

## Interfaces (produces)
`pub fn on_key(&mut self, key: KeyCode)` with the return type of on_pointer, unless stated below. KeyCode is in src/keybind.rs.

## Keys
Up, Right: +0.02; Down, Left: -0.02; PageUp, PageDown: +-0.10; Home, End: 0 and 1. The HUD stays visible as after a pointer change.

## Behaviour
- A key acts through the same functions as the pointer (setters, springs, events), so state, animation and return value are those of the matching pointer action.
- A value already at its end: nothing changes and the "nothing happened" value is returned. Every other key: the same.
- Pointer behaviour stays as it is. An empty control (no items) never panics.
- If the table asks for something this control cannot do, say so in your test spec and propose the nearest thing it can.

Check: `cargo test -p vitrum --test selfcheck_key_volume_hud` and `cargo test -p vitrum --lib components::volume_hud`.
Expected size: 15 to 40 lines plus a table test.
