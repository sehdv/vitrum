Goal: Hand the effect values to the shader
Owns: src/glass_shader.rs, src/tests/selfcheck_effect_buffer.rs
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-effects
Read first: openspec/changes/glass-effects/design.md and specs/glass-effects/spec.md.
Do not touch: committed selfcheck_ tests, other production files. In src/lib.rs and .github/workflows/ci.yml add only your own lines.
Stop rule: report a wrong or unclear spec instead of guessing.

Needs unit 01 (GpuEffects).

## Interfaces
Produces: `GlassPipeline::set_effects(&self, context: &ID3D11DeviceContext, effects: &GpuEffects) -> Result<(), CaptureError>`. The buffer starts as `GpuEffects::default()`. `draw` keeps its signature and binds the buffer at pixel slot 1.

## Behaviour
- GlassConstants does not change.
- Test on a real device: after a draw, slot 1 holds a 32-byte buffer with the values last set; a new pipeline that never got a value holds the default, not zeros of an unwritten buffer.

Check: `cargo test -p vitrum --lib glass_shader::selfcheck_effect_buffer`
Expected size: about 20 lines plus tests
