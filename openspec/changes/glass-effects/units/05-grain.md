Goal: Let the grain change over time
Owns: src/hlsl_sources.rs, src/tests/selfcheck_effect_grain.rs
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-effects
Read first: openspec/changes/glass-effects/design.md and specs/glass-effects/spec.md.
Do not touch: committed selfcheck_ tests, other production files. In src/lib.rs and .github/workflows/ci.yml add only your own lines.
Stop rule: report a wrong or unclear spec instead of guessing.
The test module is declared in src/glass_shader.rs, next to its siblings: add only those three lines there.

Needs unit 04. The grain is `(ign(px) - 0.5) * grain` in ps_glass.

## Behaviour
- The argument becomes px + 5.588238 * grain_frame (effect_light.z). Frame 0 is bit-identical to today.
- Two different frames give different grain, with the same mean (within 0.5 of 255) and the same spread (within 5 %).
- No visible drift: the grain of frame n+1 must not be a shifted copy of frame n by 1 to 8 whole px. If this formula fails that, choose one that passes and say so.
- grain 0: the frame number changes nothing.

Check: `cargo test -p vitrum --lib glass_shader::selfcheck_effect_grain`
Expected size: about 5 lines plus tests
