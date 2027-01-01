Goal: Type a one-time code into separate boxes
Owns: src/components/code_input.rs, tests/selfcheck_code_input.rs
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-components
Read first: openspec/changes/components/design.md and specs/components/spec.md.
Pattern to follow: src/components/select.rs and src/components/tab_strip.rs (struct, new, on_pointer, on_key, step, lens getters), Spring1D, UiRect.
Do not touch: committed selfcheck_ tests, other production files. In src/components/mod.rs (and src/lib.rs where the unit says so) add only your own lines; other builders do the same.
Stop rule: report a wrong or unclear spec instead of guessing.

## Produces
- `GlassCodeInput::new(bounds: UiRect, digits: usize, letters: bool)`, 1 to 12 boxes.
- `on_key(KeyCode) -> Option<String>` and `paste(&str) -> Option<String>`: Some(code) at the moment the last empty box is filled.
- `on_pointer(PointerEvent) -> bool`, `code() -> String`, `cell(i) -> Option<char>`, `cell_bounds(i) -> UiRect`, `focused() -> usize`, `clear()`, `reject()`
- `step(dt) -> bool`, `lenses() -> Vec<LensSpec>`: one per box; the focused one stands out through its lens values.

## Behaviour
- A digit fills the focused box and moves on. With letters, ASCII letters count too and become upper case. Other characters do nothing.
- Backspace empties the focused box, or, if it is empty, moves back and empties that one. Left, Right, Home and End move. Delete empties without moving.
- Pasting drops spaces and hyphens, fills from the first box when the pasted code has at least as many characters as there are boxes, otherwise from the focused one, and ignores everything if a character is not allowed.
- reject() shakes the boxes sideways for at most 0.5 s and empties them. No lens leaves bounds by more than 8 px while it shakes.
- The code is never in Debug output: it is a secret.

Check: `cargo test -p vitrum --test selfcheck_code_input`
Expected size: about 170 lines plus tests.
