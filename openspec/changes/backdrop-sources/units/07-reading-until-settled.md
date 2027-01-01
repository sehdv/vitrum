Goal: the brightness and colour reading of a window over a resting picture ends at the value of what is behind it, after a move and after a new renderer.
Owns: src/engine.rs, src/tests/selfcheck_reading_settles.rs

Worktree: `C:/Users/vsehd/github/vitrum-wt/feat-backdrop-sources`.

Fault: the worker samples the backdrop only on the first and on every 8th drawn frame (src/engine.rs:667). A window over a still picture stops drawing after a move, so `backdrop_reading`, automatic tone and vibrancy stay those of the old place. A renderer rebuilt after sleep, device loss or a monitor change (src/engine.rs:533, :563, :575) starts with brightness 0.5 and no vibrancy, while the window's `frame_counter` goes on, so mostly no sample comes either.

Behaviour
- After a move, a new picture or a new renderer, samples are taken until the smoothed reading has arrived (or the next one changes nothing), and the drawing needed for that is done; then the window rests and draws nothing. Between equally bright colours too, where no redraw comes by itself.
- A new renderer gets tone and vibrancy as before the rebuild, without a jump through 0.5.
- Captured windows over a moving backdrop keep today's rhythm of samples and its cost. Never endless drawing, also for a reading that cannot be taken.
- On another branch below this one the same place gets: no sample while the pane is solid, and `frame_counter = 0` then, so that the first glass frame samples afresh. Keep your change in a form that fits with it.
Tests: `tests/falsifier_pr32_r1_pictures.rs` shows the fault; it must pass as it is (about 90 s; it raises its windows, other programs in front can disturb it, then repeat).
Check: `cargo test -p vitrum --lib selfcheck_reading_settles`, then `cargo test -p vitrum --test falsifier_pr32_r1_pictures` once.
Do not touch: `falsifier_` files and committed `selfcheck_` files. Do not commit. Time matters: a short spec, a small fix.
Stop rule: report a wrong or unclear spec instead of guessing.
Size: about 15 lines.
