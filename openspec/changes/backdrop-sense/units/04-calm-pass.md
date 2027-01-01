Goal: Let a backdrop picture follow slowly
Owns: src/calm.rs, src/tests/selfcheck_calm.rs
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-backdrop-sense
Read first: openspec/changes/backdrop-sense/design.md and specs/backdrop-sense/spec.md.
Do not touch: committed selfcheck_ tests, other production files. In src/lib.rs and .github/workflows/ci.yml add only your own lines.
Stop rule: report a wrong or unclear spec instead of guessing.
Add `cargo test --lib calm::` to ci.yml next to its siblings.

New module; copy the form of src/blur.rs for textures, shader and passes. The shader text lives in this file.

## Interfaces
Produces, crate-private unless marked:
- public `CalmParams { seconds: f32, hold: bool }`, default 0 and false; seconds limited to 0..=30; `is_on(self)`.
- `CalmPass::new(device)`, `run(&mut self, device, context, current: &ID3D11ShaderResourceView, size: (u32, u32), params: CalmParams, dt: f32) -> Result<ID3D11ShaderResourceView, CaptureError>`, `reset(&mut self)`, `is_settling(&self) -> bool`, `note_new_backdrop(&mut self)`.

## Behaviour
- History is R16G16B16A16_UNORM, two textures used in turn. New history = lerp(old, current, alpha), alpha = 1 - exp(-dt / seconds). dt negative or NaN counts as 0, over 1 s as 1 s.
- The first run, a run after reset and a run with another size copy the current picture as it is.
- hold: the picture does not change until hold is off, reset or another size.
- is_settling is true after note_new_backdrop until the elapsed time makes the rest smaller than 1/512 of the full range for any picture; then the last run copies the current picture exactly, so it ends on the right one.
- Two runs of dt give the same as one of 2 dt, within 1 of 255.
- Never read and write the same texture; unbind after the draw.
- Tests on a real device with small textures, inline by path like src/tests/selfcheck_liquid_state.rs.

Check: `cargo test -p vitrum --lib calm::`
Expected size: about 170 lines plus tests
