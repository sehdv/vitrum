Goal: a wheel or key step counts from where the glide is going, so a step back is never refused.
Owns: src/components/scroll_area.rs, tests/selfcheck_scroll_steps.rs

Worktree: `C:/Users/vsehd/github/vitrum-wt/feat-components`.

Fault: `on_wheel` (src/components/scroll_area.rs:154) asks the shown offset whether there is room. Before the next frame has moved it, a step back at either end is refused with `false` and the earlier glide runs on: End, then Home at once, ends at the bottom. `on_key`, `GlassTable::on_wheel` and `GlassTextArea::on_wheel` go through the same code.

Behaviour
- Steps with no frame in between add up in both directions, each limited to the ends, and the content comes to rest there.
- A step with no room in its direction, counted from the target, still returns `false` and changes nothing, so an outer area can take it.
- If src/scroll.rs has no getter for the target, say in the spec what you need there and wait.
Check: `cargo test -p vitrum --test selfcheck_scroll_steps --test selfcheck_scroll_area`, then `cargo test -p vitrum --test falsifier_pr25_r1_components` once (home_, wheel_).
Size: about 10 lines.
Tests: `tests/falsifier_pr25_r1_components.rs` shows the fault; it must pass as it is. Your own go in the file above.
Do not touch: `falsifier_` files and committed `selfcheck_` files. Other builders work in this worktree on other files of src/components. Do not commit.
Stop rule: report a wrong or unclear spec instead of guessing.
