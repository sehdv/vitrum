Goal: Read the brightness once more when drawing stops after an unread frame
Owns: src/engine.rs, its inline tests
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\fix-stale-backdrop
Read first: openspec/changes/fix-stale-backdrop/proposal.md and specs/backdrop-freshness/spec.md.
Do not touch: other production files, existing tests.
Stop rule: report a wrong or unclear spec instead of guessing.

## The fault
run_worker (src/engine.rs:407) samples when frame_counter is 1 or a multiple of 8. If the last drawn frame is not one of those, the last change is never read and the look stays light over dark or the other way round.

## Behaviour
- Keep today's rule for drawn frames.
- When render_frame returns Ok(false) and at least one frame was drawn since the last sample, take one sample then, with the same follow-up as today (tracker, set_backdrop_luma, vibrancy). Share the follow-up; do not copy it.
- That sample can change the look and cause another drawn frame, and the reading is smoothed (src/luma.rs). Reading and drawing must come to rest over a still backdrop: read src/luma.rs and set_backdrop_luma, and say in your test spec why it stops and after at most how many samples. If the present thresholds do not make it stop, report BLOCKED with the numbers.
- With no drawn frame since the last sample, Ok(false) costs nothing: no readback.
- A failed sample (None) does not count as read, but must not be retried on every idle tick either: at most once more per drawn frame.
- Keep the "when to sample" rule in a small pure type that a test can drive without a window.

## Tests the lead insists on
- The pure rule driven with 1 to 20 drawn frames followed by idle ticks: exactly one sample after the last drawn frame, then none.
- The rule and the real tracker together, white backdrop after black: the number of samples until rest, and that the final reading is white within the tracker's own tolerance.
- The existing cadence for a backdrop that never stops: samples on 1, 8, 16, ...

Check: `cargo test -p vitrum --lib engine::`
Expected size: about 40 lines plus tests.
