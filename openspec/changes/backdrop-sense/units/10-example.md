Goal: an example shows watches, calm glass and the brightness grid over a moving and a resting backdrop.
Owns: examples/m15_sense.rs

Worktree: `C:/Users/vsehd/github/vitrum-wt/feat-backdrop-sense`.

Use: `examples/m14_picture.rs` for the shape of an example (window class, message loop, how it ends by itself, its arguments). Everything through `GlassEngine` only: `set_watch`, `take_backdrop_events`, `set_calm`, `set_grid`, the getter of the grid (src/engine.rs), `BackdropGrid::ink` and its calmest spot (src/backdrop_grid.rs). Read their signatures in the code.

Behaviour
- It opens its own backdrop window, 900 x 600, that paints moving coloured bars for 4 s, then stands still for 4 s, and so on; `--still` never moves it, `--seconds N` ends the run after N seconds (default: until Esc).
- Above it a glass window of 640 x 400 with a watch on its left half and one on its right half, and the grid on. Only the left half of the backdrop moves.
- It prints one line per event with the time since the start, the watch's name and the event, and once a second: frames drawn so far, the ink for the top row and the calmest spot for a 160 x 40 label.
- It draws the label (a lens) at the calmest spot, and moves it only after a Still event.
- Keys: C turns calm on (2 s) and off, H holds and releases, Esc ends. `--calm` starts with calm on.
- It ends with exit code 0 and one line: events per watch, frames drawn while the backdrop moved and while it stood still.
Tests: none of its own; the real window run proves it.
Check: `cargo check -p vitrum --example m15_sense`. Do not run it; an artisan does.
Do not touch: src/, tests/. Do not commit.
Stop rule: report a wrong or unclear spec instead of guessing, also any method that is awkward to use from here: that is a finding.
Size: at most 300 lines.
Proofread: no
