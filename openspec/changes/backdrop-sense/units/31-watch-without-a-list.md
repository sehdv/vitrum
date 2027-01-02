Goal: a frame without a list of changed areas makes a watch report a change only when the pixels in its own area changed.
Owns: src/backdrop_feed.rs, src/tests/selfcheck_watch_without_list.rs
Callers: src/renderer.rs (the call of `self.watches.note` and what it needs; the file may not pass 1500 lines)

Worktree: `C:/Users/vsehd/github/vitrum-wt/feat-backdrop-sense`.

Fault: `list_after_drain` (src/wgc.rs:64) gives `None` when the capture pool may have dropped a frame. `WatchFeed::note` (src/backdrop_feed.rs, `None if frame.is_some() => Changed::Everything`) takes that as a change of the whole window. On a busy desktop such frames come often. Seen in a real window (example `m15_sense`): with a resting backdrop each watch reports 5 to 17 `Changed`/`Still` events in 12 s instead of one `Still`; with only the left half moving, the watch on the resting right half gives the same events as the left one; and after the movement stops `Still` does not come, and a new movement gives no `Changed` of its own.

Behaviour
- A frame with a list: as today.
- A frame without a list: each watch whose area (with its margin, as the state counts it) holds the same pixels as at its last look hears nothing; a watch whose pixels differ hears a change. Our own glass is not in the captured frame.
- A moved or resized window, and the first note after a pause, still count everything.
- Still sources keep their present behaviour: a new picture counts as a change.
- Without watches there is no extra GPU work and no copy; with watches the comparison costs only on frames without a list (a copy of the area behind the window may be kept up to date on the frames that have changes). Use what the crate has: `same_pixels` in src/renderer.rs and its module.
- No blocking readback in the render path beyond what `same_pixels` already does.
Tests: real windows with two painted halves and frames without a list forced as in `src/tests/selfcheck_calm_renderer_rest.rs`; the exact events of both watches for: all at rest; left moves, right rests; movement stops; movement starts again. A table test of the decision without a window.
Check: `cargo test -p vitrum --lib selfcheck_watch_without_list`, then `cargo test -p vitrum --lib selfcheck_watch_feed`.
Do not touch: committed `selfcheck_` and `falsifier_` files. Do not commit. Time matters: a short spec and attack.
Stop rule: report a wrong or unclear spec instead of guessing. In your STATUS: SPEC say how you keep the copy and what it costs.
Size: about 40 lines.
