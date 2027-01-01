Goal: Draw a window with its effects
Owns: src/renderer.rs, src/tests/selfcheck_effect_state.rs
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-effects
Read first: openspec/changes/glass-effects/design.md and specs/glass-effects/spec.md.
Do not touch: committed selfcheck_ tests, other production files. In src/lib.rs and .github/workflows/ci.yml add only your own lines.
Stop rule: report a wrong or unclear spec instead of guessing.

Needs units 01, 02.

## Interfaces
Produces: `GlassRenderer::set_effects(&mut self, effects: GlassEffects)`; copy the form of set_liquid and LiquidState.

## Behaviour
- render_frame steps the clock with the same dt as the lenses; a due picture sets `dirty`.
- set_effects with the same value does nothing; with a new one it sets `dirty`.
- is_animating stays as it is: effects must not wake the worker every 8 ms.
- Effects with speed 0 and no grain motion never set `dirty` after their first frame.
- The buffer is written before each draw, only if its values changed.

Check: `cargo test -p vitrum --lib renderer::selfcheck_effect_state`
Expected size: about 40 lines plus tests
