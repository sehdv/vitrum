Goal: a pane that was solid is toned at once for what lies behind it when its glass returns.
Owns: src/engine.rs, src/tests/selfcheck_tone_after_solid.rs

Worktree: `C:/Users/vsehd/github/vitrum-wt/feat-accessibility`.

Fault: while a pane is solid no blur runs, so `sample_tiny_backdrop_bgra` falls back to the middle of the whole monitor (src/renderer.rs:473). The worker (src/engine.rs:611) feeds that to the window's tracker and renderer on the first frame and on every 8th. When the glass returns, the next sample comes only at the 8th drawn frame and is smoothed in slowly, so on a still screen a wrong tone stays: over black 1b1b1a instead of 040303.

Behaviour
- No sample is taken while the pane is solid, and `backdrop_reading` keeps its last value then.
- The first glass frame after a solid time samples and takes the value over at once, as the first frame of a new renderer does, also for a pane first drawn solid and for any number of redraws while solid. The right answer is that of a pane that was never solid.
- A pane that is never solid samples exactly as today.
- Leaving out samples alone is not enough, and never sampling is wrong: both are tried by the tests.
- If src/renderer.rs has to say whether it is solid, name what you need in the spec and wait.
Check: `cargo test -p vitrum --lib selfcheck_tone_after_solid`, then `cargo test -p vitrum --test falsifier_pr28_r1_accessibility` once (solid, keeps_glass_).
Size: about 10 lines.
Tests: `tests/falsifier_pr28_r1_accessibility.rs` shows the fault; it must pass as it is. Your own go in the file above.
Do not touch: `falsifier_` files and committed `selfcheck_` files. Other builders work in this worktree on other files. Do not commit.
Stop rule: report a wrong or unclear spec instead of guessing.
