Goal: effects keep the time they had reached when a window gets a new renderer.
Owns: src/engine.rs, src/tests/selfcheck_effect_clock_kept.rs
Callers: src/renderer.rs (one small accessor pair for the clock, nothing else)

Worktree: `C:/Users/vsehd/github/vitrum-wt/feat-effects`.

Fault: each new `GlassRenderer` starts with a fresh `EffectState` (src/renderer.rs:475), so the clock returns to phase 0. `attach_renderer` (src/engine.rs, near :825) hands over the effect values but not their time. Film or water that moved and stands still at speed 0 jumps to another picture after an attach of the same window, a rebuild after sleep or a lost device, or a move to another monitor.

Behaviour
- Each window keeps its own effect clock (phase and grain frame) through every kind of new renderer: attached again with the same or other options, while shown or hidden, and each rebuild of the worker loop. It lives with the window's `effects` and is never shared between windows.
- Detach forgets it, as it forgets the effects.
- The first frame of the new renderer already shows the kept picture.
- Branches above this one change `attach_renderer` too (a further argument for lenses): prefer passing the clock together with the effects over a new argument.
Tests: `still` tests in `tests/falsifier_pr29_r1_effects.rs` show the fault; they must pass as they are (real windows; other programs in front can disturb them, then repeat).
Check: `cargo test -p vitrum --lib selfcheck_effect_clock_kept`, then `cargo test -p vitrum --test falsifier_pr29_r1_effects still`.
Another builder works in `src/renderer.rs` (`EffectState::step` and its call in `render_frame`): leave those lines alone and re-read the file before you edit it.
Do not touch: `falsifier_` files and committed `selfcheck_` files. Do not commit. Time matters: a short spec, a small fix.
Stop rule: report a wrong or unclear spec instead of guessing.
Size: about 15 lines.
