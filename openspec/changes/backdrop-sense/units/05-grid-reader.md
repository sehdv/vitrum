Goal: Shrink and read the backdrop without waiting
Owns: src/grid_reader.rs, src/tests/selfcheck_grid_reader.rs
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-backdrop-sense
Read first: openspec/changes/backdrop-sense/design.md and specs/backdrop-sense/spec.md.
Do not touch: committed selfcheck_ tests, other production files. In src/lib.rs and .github/workflows/ci.yml add only your own lines.
Stop rule: report a wrong or unclear spec instead of guessing.
Add `cargo test --lib grid_reader::` to ci.yml next to its siblings.

Needs unit 02. New module; copy the form of src/blur.rs.

## Interfaces
Produces, crate-private: `GridReader::new(device)`, `request(&mut self, context, source: &ID3D11ShaderResourceView, source_size: (u32, u32), uv_rect: [f32; 4]) -> Result<bool, CaptureError>` (false while one is under way), `try_take(&mut self, context) -> Result<Option<BackdropGrid>, CaptureError>`, `cancel(&mut self)`.

## Behaviour
- Draws the uv_rect of the source into 64 x 36 px, each the true mean of what it covers: halve step by step with a box filter, or take enough samples; a one-px checkerboard on a 2560 x 1440 source must give mid-grey in every cell within 3 of 255.
- Copies to a staging texture and maps it with D3D11_MAP_FLAG_DO_NOT_WAIT: not ready gives Ok(None), never a wait.
- Parts of uv_rect outside the source repeat the edge.
- After cancel, an older result is never returned.

Check: `cargo test -p vitrum --lib grid_reader::`
Expected size: about 180 lines plus tests
