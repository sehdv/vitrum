Goal: a renderer can be given an outline
Owns: src/renderer.rs, src/tests/selfcheck_outline_renderer.rs
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-accessibility
Do not touch: other production files, committed selfcheck_ files.
Stop rule: report a wrong or unclear spec instead of guessing.

## Behaviour
- pub(crate) fn set_outline(&mut self, outline: GlassOutline): passes it to GlassPipeline::set_outline and sets dirty when it differs from the present one; the same value does nothing (compare after sanitizing, so NaN does not redraw for ever).
- A new renderer has none.
- Tests like the other small state tests in src/tests/, plus one on a live renderer (SKIP printed without capture): one frame after a change, none after the same value.
Check: cargo test -p vitrum --lib renderer::
Expected size: about 12 lines plus tests.
