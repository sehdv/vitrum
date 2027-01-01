Goal: a screen reader cannot put the focus on the disabled Volume slider of the example.
Owns: examples/m13_access.rs, tests/selfcheck_example_focus.rs

Worktree: `C:/Users/vsehd/github/vitrum-wt/feat-accessibility`.

Fault: `App::apply` (examples/m13_access.rs:205) takes Focus for every id before it checks that the slider is disabled. Tab passes over it, and turning the sound off moves the focus away from it.

Behaviour
- Focus from a screen reader is taken exactly for the ids that Tab reaches in that state, and refused for all others, unknown ids included; the slider has it again once the sound is on. One source decides this for both, not a second list.
- Nothing else of `App` changes.
Check: `cargo test -p vitrum --test selfcheck_example_focus --test selfcheck_example_keys`, then `cargo test -p vitrum --test falsifier_pr28_r1_accessibility` once (a_screen_reader_).
Size: about 5 lines.
Tests: `tests/falsifier_pr28_r1_accessibility.rs` shows the fault; it must pass as it is. Your own go in the file above.
Do not touch: `falsifier_` files and committed `selfcheck_` files. Other builders work in this worktree on other files. Do not commit.
Stop rule: report a wrong or unclear spec instead of guessing.
