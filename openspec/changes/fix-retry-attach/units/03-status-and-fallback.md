Goal: a failed attempt reports the same status as before for a window that once had glass, and a kept window takes the fallback picture at its next attempt.
Owns: src/engine.rs, src/tests/selfcheck_retry_status.rs

Worktree: `C:/Users/vsehd/github/vitrum-wt/fix-retry-attach`. Another builder works here on src/dcomp.rs; leave it alone.

Fault: this branch keeps a window whose attach failed and reads its status from `failed_status` (src/engine.rs:510) in the Attach arm and in both rebuilds of `run_worker`. The branches merged in since bring tests for the fallback picture and for kept lenses, and five of them fail in CI:
- `selfcheck_keep_lenses::lenses_changed_while_no_renderer_can_be_made_are_all_in_the_one_that_comes` (line 267) and `fallback_image_tests::a_window_that_cannot_be_captured_shows_the_fallback_picture` ("hidden then shown, none set"): want `Recovering`, get `Fallback`.
- `fallback_image_tests::a_fallback_picture_reaches_only_windows_attached_after_it` ("set after the failure"): want `Fallback`, get `Running`.
- `selfcheck_fallback_image::any_order_of_commands_leaves_each_window_with_the_right_source` (line 228) and `every_error_gives_the_picture_only_when_it_is_for_good` (line 107): a window without a renderer is now kept.

Behaviour
- A window that once had a renderer reads `Recovering` after every failed rebuild, as before this branch. `Fallback` between attempts is only for a window that never had glass since its attach and whose error is not known as recoverable.
- A kept window without glass uses the fallback picture that is set at its next attempt, and then reads `Running`. That is wanted: the three tests of the last two points then demand something outdated. Do not edit them; list each line with the value it should have now, and the lead changes them.
- `set_fallback_image`'s doc comment says what happens to windows that failed earlier.
- The retries, their delays and detach stay as units/01 and the committed `selfcheck_retry_attach` have them.
Check: `cargo test -p vitrum --lib selfcheck_retry`, then once `cargo test -p vitrum --lib fallback_image` and `cargo test -p vitrum --lib selfcheck_keep_lenses`.
Do not touch: `falsifier_` files and committed `selfcheck_` files. Do not commit.
Stop rule: report a wrong or unclear spec instead of guessing.
Size: about 10 lines.
