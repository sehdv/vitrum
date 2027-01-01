Goal: a solid pane shows no glass effects
Owns: src/renderer.rs, src/tests/selfcheck_effects_solid.rs
Worktree: C:\Users\vsehd\github\vitrum-wt\feat-effects
Read first: src/renderer.rs (EffectState, SolidBackdrop and its pane(), set_effects, set_solid_backdrop, render_frame), src/tests/selfcheck_effect_state.rs, src/tests/selfcheck_solid_fill.rs.
Do not touch: other production files (another builder edits src/engine.rs in this worktree now), committed selfcheck_ files, tests/falsifier_* files.

## Facts
- A solid pane is what high contrast and "transparency off" give. SolidBackdrop::pane removes everything that would shade or light its flat middle; the effects came from another branch and are not removed yet.

## Behaviour
- While a solid backdrop is set, the shader buffer holds GpuEffects::default(), and moving effects cause no redraw.
- When it is taken away, the window's effects are there again in the first frame, without being set anew. Effects set meanwhile count.
- Without a solid backdrop nothing changes, neither bytes nor the number of frames.

## Tests
- Without a window, on the state structs: sequences of set effects, set solid and step against a small model.
- Drawn, on WARP: a solid pane with each ready-made effect set is byte for byte the solid pane without effects. It must fail on the present code.
Check: cargo test -p vitrum --lib selfcheck_effects_solid
Expected size: about 10 lines plus tests.
Stop rule: report a wrong or unclear spec instead of guessing.
