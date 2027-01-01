Goal: a renderer can jump to the end of its lens and presence movements
Owns: src/renderer.rs, src/tests/selfcheck_finish_motion.rs
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-accessibility
Needs: 03a (LensBank::finish).
Do not touch: other production files, committed selfcheck_ files, existing tests.

## Behaviour
- pub(crate) fn finish_motion(&mut self) on GlassRenderer: calls LensBank::finish and snaps the presence of the liquid state (LiquidState::set can snap, src/renderer.rs:76) to its target.
- It sets dirty only when something shown changed, so the end state is drawn once. On a renderer at rest it neither draws nor sets dirty.
- Afterwards is_animating() is false until a new movement starts.
- Keep the presence part in LiquidState so a test can drive it without a window. A live-renderer test may skip without capture, but prints SKIP as the tests in src/engine.rs do.
- src/renderer.rs must stay below 1500 lines.

Check: cargo test -p vitrum --lib renderer::
Expected size: about 20 lines plus tests.
Stop rule: report a wrong or unclear spec instead of guessing.
