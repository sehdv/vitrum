Goal: Draw glass over a picture or a texture
Owns: src/renderer.rs, tests/selfcheck_still_renderer.rs
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-backdrop-sources
Read first: openspec/changes/backdrop-sources/design.md and specs/backdrop-sources/spec.md.
Do not touch: committed selfcheck_ tests, other production files. In src/lib.rs add only your own lines; other builders do the same.
Stop rule: report a wrong or unclear spec instead of guessing.
Needs: unit 05-still-source.md (src/still_source.rs, class StillSource) and finish_motion from the accessibility branch. Both are in when this unit starts.

## Interfaces
Produces on GlassRenderer:
- `attach_image(hwnd: Hwnd, image: &BackdropImage, area: BackdropArea, options: GlassOptions) -> Result<Self, CaptureError>`: through StillSource::from_image.
- `attach_texture(hwnd: Hwnd, texture: &ID3D11Texture2D, area: BackdropArea, options: GlassOptions) -> Result<Self, CaptureError>`: through StillSource::from_texture, which refuses unusable textures.
- `set_backdrop_image(&mut self, image: &BackdropImage, area: BackdropArea) -> Result<(), CaptureError>`: only on a renderer over a picture; an error otherwise.
- `backdrop_changed(&mut self)`: the next render_frame draws again.

## Behaviour
- The field capture becomes a private enum: the monitor capture, or a StillSource. render_frame, mode, is_capture_closed (false), sync_exclusions (Ok), set_min_update_interval (false) and sample_tiny_backdrop_bgra work for both. attach and everything about captured windows stays the same.
- BackdropArea::Window: the frame's area is cover_rect of the present window rectangle, worked out on every drawn frame.
- For a still source the shader's window rectangle in the texture comes from StillSource::uv_rect, not from window_uv_rect (that one assumes one texel per screen pixel). Check that the sampler clamps at the edge and that blur base size and everything else derived from the window's texel region also follow the scale: glass over a picture at 0.5x and 2x shows the right part at the right size.
- State the app relies on: our drawing changes the immediate context. Say so in the doc of attach_texture (the app sets its own state again after render_frame).
- At rest render_frame returns false and does no GPU work.

Check: `cargo test -p vitrum --test selfcheck_still_renderer` (hidden real windows, as the tests in src/engine.rs:686 make them)
- src/renderer.rs stays below 1500 lines.

Expected size: about 110 lines plus tests.
