Goal: a hit test on a rectangle whose fields are no real numbers answers instead of panicking.
Owns: src/components/mod.rs, tests/selfcheck_hit_test_odd.rs

Worktree: `C:/Users/vsehd/github/vitrum-wt/feat-components`.

Fault: `UiRect::hit_test` (src/components/mod.rs:210) clamps with a NaN maximum and panics when width and height are NaN. The fields of `UiRect` are public, so a literal skips the checks of `UiRect::new`. A click on a `GlassToggleGroup`, `GlassTextArea` or `GlassPillInput` with such bounds panics.

Behaviour
- `hit_test` never panics, for any f32 in any field, radius and point; where a field it needs is NaN the answer is no hit. Every rectangle made by `UiRect::new` gives exactly the answer it gives today (compare bit for bit with a copy of the old code in your test).
- Look for the same clamp in the other methods of `UiRect` and fix it there too.
Check: `cargo test -p vitrum --test selfcheck_hit_test_odd`, then `cargo test -p vitrum --test falsifier_pr25_r1_components` once (a_click_on_a_toggle_group_, a_press_on_a_text_area_). The position test and odd_bounds_ need unit 16 as well.
Size: about 5 lines.
Tests: `tests/falsifier_pr25_r1_components.rs` shows the fault; it must pass as it is. Your own go in the file above.
Do not touch: `falsifier_` files and committed `selfcheck_` files. Other builders work in this worktree on other files of src/components. Do not commit.
Stop rule: report a wrong or unclear spec instead of guessing.
