Goal: `show_above` never panics on a rectangle with NaN or infinite fields.
Owns: src/components/context_bar.rs, tests/selfcheck_nan_context_bar.rs
Proofread: no
Worktree: C:/Users/vsehd/GitHub/vitrum-wt/feat-accessibility

## Facts
- `UiRect` has public fields (src/components/mod.rs), so an app can build one that skips the cleaning in `UiRect::new`. `f32::clamp` panics when a bound is NaN.
- src/components/context_bar.rs `show_above` clamps to `viewport.x` and `viewport.y` as they come.

## Behaviour
- Pass each incoming rectangle once through `UiRect::new` at the top of `show_above`. For finite rectangles with sizes of 0 or more nothing changes, bit for bit.

## Tests
- A table with NaN, both infinities, f32::MAX and f32::MIN in each field of each rectangle: no panic, and every rect and lens the control gives afterwards is finite for NaN and infinite input.
- A table of ordinary rectangles whose positions are worked out by hand and stay as they were.

Check: cargo test -p vitrum --test selfcheck_nan_context_bar
Do not touch: any committed selfcheck_ file, tests/selfcheck_nan_controls.rs.
Stop rule: report a wrong or unclear spec instead of guessing.
Size: 1 to 3 lines of code.
