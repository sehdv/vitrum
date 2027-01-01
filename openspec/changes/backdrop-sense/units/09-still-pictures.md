Goal: a new picture of a still source counts as a change for the watches and for calm glass.
Owns: src/renderer.rs, src/tests/selfcheck_still_sense.rs

Worktree: `C:/Users/vsehd/github/vitrum-wt/feat-backdrop-sense`. Another builder works here on src/engine.rs; leave it alone.

Fault (by reading): `render_frame` sets `got_new_frame` only for the monitor capture. A new picture of a still source sets `got_new_picture`, which only the grid reads. So `watches.note` and calm's `note_new_backdrop` never hear of it: a watch over an image or an app texture never fires, and calm glass may jump to the new picture or keep the old one.

Behaviour
- A new picture of a still source (`set_backdrop_image`, `backdrop_changed`) is a change everywhere behind the window: watches wake, calm follows slowly, held calm keeps its picture.
- A picture that did not change stays at rest: no events, no redraw.
- The monitor capture behaves as before in every respect.
- src/renderer.rs must stay under 1500 lines; it has about 1485. If it gets tight, move the code of `read_grid` and `request_grid` nowhere: report it.

Tests: still sources as in src/tests/selfcheck_grid_renderer.rs; no wait longer than 5 s.
Check: `cargo test -p vitrum --lib selfcheck_still_sense`, then once `cargo test -p vitrum --lib selfcheck_grid_renderer`.
Do not touch: committed `selfcheck_` and `falsifier_` files. Do not commit.
Stop rule: report a wrong or unclear spec instead of guessing.
Size: about 8 lines of code.
