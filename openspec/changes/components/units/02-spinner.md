Goal: Show that work is going on
Owns: src/components/spinner.rs, tests/selfcheck_spinner.rs
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-components
Read first: openspec/changes/components/design.md and specs/components/spec.md.
Pattern to follow: src/components/select.rs and src/components/tab_strip.rs (struct, new, on_pointer, on_key, step, lens getters), Spring1D, UiRect.
Do not touch: committed selfcheck_ tests, other production files. In src/components/mod.rs (and src/lib.rs where the unit says so) add only your own lines; other builders do the same.
Stop rule: report a wrong or unclear spec instead of guessing.

## Produces
- `GlassSpinner::new(bounds: UiRect)`, `set_active(bool)`, `step(dt) -> bool`, `lenses() -> [LensSpec; 3]`, `opacity() -> f32`.

## Behaviour
- Three glass drops run round a circle inside bounds, one turn in 1.1 s. Their speed varies over a turn, so they gather and spread: the gap between neighbours goes from 0.45 to 1.0 of an even third. Same period for all, so the pattern repeats exactly every turn.
- No lens leaves bounds. Drop diameter is a quarter of the shorter side.
- set_active(false) fades out within 0.3 s (spring); then step returns false and the lenses have opacity 0. While active, step returns true.
- Not finite or negative dt changes nothing. After an hour of steps the angle is still exact: keep the phase within one turn.
- A hidden spinner that is activated again starts where it stopped.

Check: `cargo test -p vitrum --test selfcheck_spinner`
Expected size: about 80 lines plus tests.
