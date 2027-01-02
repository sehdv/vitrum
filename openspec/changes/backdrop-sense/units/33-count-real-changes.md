# Count the pixels that really changed

Goal: watches, calm glass and the grid go by the pixels that changed, not by the areas Windows lists.
Owns: src/backdrop_feed.rs, src/same_pixels.rs
Callers: src/sensor.rs, src/renderer.rs (only the calls of `note_with`, `changed_behind` and `read_grid`; the file is at 1498 lines and may not pass 1500)

Worktree: `C:/Users/vsehd/github/vitrum-wt/4babbd2` (detached; the lead carries your change over). Another builder works in another worktree on the calm drawing and the settling in src/renderer.rs. Leave those alone.

Faults (tests/falsifier_pr34_r1_sense.rs, locked, reproduces both)
1. A listed area that equals the glass rectangle, or pieces that cover it, is discarded as the echo of our own present for two frames after every present (`changed_in_window`, `Echo`). Watches, calm and grid lose real changes that way, all of them while the glass draws.
2. `min_change_px` is compared with the listed area (the whole watch without a list). One changed pixel in a program that repaints its whole window wakes a watch that asked for 100.

Behaviour
- An area that may be our echo is decided by the pixels: our glass is not in the captured frame, so an echo changes none. This holds for watches, calm and grid.
- `min_change_px` counts pixels inside the watch that differ from the last look. That is what the spec scenario "Small changes" and the field's doc promise, so they win over the locked selfcheck_watch_listed.rs and selfcheck_watch_without_list.rs. Name the lines there that have to change; you may change those two files only for the count.
- A change under the threshold neither wakes a watch nor is forgotten: say in the spec how small changes that add up over frames are treated, and choose the simplest rule that the field's doc allows.
- A comparison or count without an answer in time counts as a change, as today.
- No watch, calm off, grid off: no extra work. Glass over a still screen stays at rest. Counting may use a small compute or pixel pass with an occlusion query or reduction; no longer wait than `same_pixels` has today.
Tests: a new selfcheck file for what the locked tests leave open.
Check: `cargo test -p vitrum --test falsifier_pr34_r1_sense -- changes_that_look a_change_of_exactly keeps_our_own four_changed min_change_px`, `cargo test -p vitrum --lib selfcheck_watch`, `cargo test -p vitrum --lib same_pixels`.
Do not touch other committed `falsifier_` and `selfcheck_` files. Do not commit. A short STATUS: SPEC; time matters.
