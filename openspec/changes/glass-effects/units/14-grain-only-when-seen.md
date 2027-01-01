Goal: moving grain asks for frames only when the look shows grain.
Owns: src/renderer.rs, src/tests/selfcheck_grain_due.rs

Worktree: `C:/Users/vsehd/github/vitrum-wt/feat-effects`.

Fault: `EffectState::step` (src/renderer.rs:163, called at :708) makes a picture due about 12 times a second while `grain_motion` is on. The shader draws no grain when the look's grain is 0.001 or less (see src/hlsl_sources.rs), and the default look has 0, so the same picture is drawn again and again.

Behaviour
- Grain motion counts only while the grain the renderer shows now (its current, possibly animated, look value, as written to the shader) is above the shader's limit; NaN and negative values count as none. Film and water keep their pace on every look.
- When a look with grain comes, the grain moves at once.
- The effect clock is otherwise unchanged: stopping keeps the phase.
Tests: `moving_grain_` in `tests/falsifier_pr29_r1_effects.rs` show the fault; they must pass as they are (real windows; other programs in front can disturb them, then repeat).
Check: `cargo test -p vitrum --lib selfcheck_grain_due`, then `cargo test -p vitrum --test falsifier_pr29_r1_effects moving_grain`.
Known: `live_effects_stop_and_start_with_the_setting` uses the default look; the lead changes it. Keep the file under 1500 lines.
Do not touch: `falsifier_` files and committed `selfcheck_` files. Do not commit. Time matters: a short spec, a small fix.
Stop rule: report a wrong or unclear spec instead of guessing.
Size: about 5 lines.
