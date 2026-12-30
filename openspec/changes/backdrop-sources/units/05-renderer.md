Goal: Draw glass over a picture or a texture
Owns: src/renderer.rs, tests/selfcheck_still_renderer.rs
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-backdrop-sources
Read first: openspec/changes/backdrop-sources/design.md and specs/backdrop-sources/spec.md.
Do not touch: committed selfcheck_ tests, other production files. In src/lib.rs add only your own lines; other builders do the same.
Stop rule: report a wrong or unclear spec instead of guessing.
Needs: units 01, 02, 03.
Before this unit starts the lead merges the branches that also change src/renderer.rs. Read the file as it is then.

## Interfaces
Produces on GlassRenderer:
- `attach_image(hwnd: Hwnd, image: &BackdropImage, area: BackdropArea, options: GlassOptions) -> Result<Self, CaptureError>`: own device (src/d3d.rs), immutable BGRA texture.
- `attach_texture(hwnd: Hwnd, texture: &ID3D11Texture2D, area: BackdropArea, options: GlassOptions) -> Result<Self, CaptureError>`: the texture's own device and immediate context.
- `set_backdrop_image(&mut self, image: &BackdropImage, area: BackdropArea) -> Result<(), CaptureError>`: only on a renderer over a picture; an error otherwise.
- `backdrop_changed(&mut self)`: the next render_frame draws again.

## Behaviour
- The field capture becomes a private enum: the monitor capture, or a still source (device, context, area). render_frame, mode, is_capture_closed (false), sync_exclusions (Ok), set_min_update_interval (false) and sample_tiny_backdrop_bgra work for both. attach and everything about captured windows stays the same.
- BackdropArea::Window: the frame's area is cover_rect of the present window rectangle, worked out on every drawn frame.
- A texture that cannot be read by a shader (no D3D11_BIND_SHADER_RESOURCE), is multisampled, is an array, or has a format other than BGRA8, RGBA8, RGB10A2 or RGBA16F is refused with an error that names the reason.
- State the app relies on: our drawing changes the immediate context. Say so in the doc of attach_texture (the app sets its own state again after render_frame).
- At rest render_frame returns false and does no GPU work.

Check: `cargo test -p vitrum --test selfcheck_still_renderer` (hidden real windows, as the tests in src/engine.rs:686 make them)
Expected size: about 170 lines plus tests.
