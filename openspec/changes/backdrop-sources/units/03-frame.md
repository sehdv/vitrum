Goal: Let a frame stand for any texture
Owns: src/wgc.rs, src/tests/selfcheck_still_frame.rs
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-backdrop-sources
Read first: openspec/changes/backdrop-sources/design.md and specs/backdrop-sources/spec.md.
Do not touch: committed selfcheck_ tests, other production files. In src/lib.rs add only your own lines; other builders do the same.
Stop rule: report a wrong or unclear spec instead of guessing.

CapturedFrame (src/wgc.rs:54) always holds a Direct3D11CaptureFrame, which keeps the pool's texture alive. A texture of our own needs none.

## Interfaces
Produces: `pub(crate) fn from_texture(texture: ID3D11Texture2D, area: ScreenRect) -> CapturedFrame`: size read from the texture's description, monitor_rect = area, dirty_regions None. `pub(crate) fn set_area(&mut self, area: ScreenRect)`.

## Behaviour
- The field _frame becomes an Option. Everything about captured frames stays the same.
- Test inline by path, as src/renderer.rs does with src/tests/selfcheck_liquid_state.rs: make a real texture on a D3D11 device (the helper is in src/d3d.rs:246 ff.), check size, area, None for dirty regions, and that the frame keeps the texture alive after the caller drops its own reference.

Check: `cargo test -p vitrum --lib wgc::selfcheck_still_frame`
Expected size: about 25 lines plus tests.
