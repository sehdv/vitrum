Goal: Draw a pane over a flat colour instead of the screen
Owns: src/renderer.rs, src/tests/selfcheck_solid_backdrop.rs
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-accessibility
Read first: openspec/changes/accessibility/design.md and specs/.
Do not touch: committed selfcheck_ tests, the shader, other production files.
Stop rule: report a wrong or unclear spec instead of guessing.

## Facts
- The shader reads the screen only through two textures, sharp_tex and blur_tex (src/hlsl_sources.rs:110). GlassPipeline::draw takes their views (src/glass_shader.rs:165). A 1x1 texture gives the same colour for every coordinate, so no shader change is needed.
- render_frame (src/renderer.rs:296) redraws on a new frame, moved bounds, dirty or animation.

## Produces
- `GlassRenderer::set_solid_backdrop(&mut self, rgb: Option<[f32; 3]>)` (same visibility as set_look). None is the default.

## Behaviour
- Some: both texture slots get one 1x1 B8G8R8A8_UNORM texture of that colour (values clamped to 0..1, a non-finite value counts as 0). No blur pass runs. Tint, rim light, lenses, shadow and liquid shapes work as before.
- While solid, a new screen frame alone causes no redraw: the picture does not depend on it.
- Setting the same value again changes nothing. A new value, or None, redraws once. The texture is made once per colour, not per frame.
- None: every pixel as today.
- The brightness reading (sample_tiny_backdrop_bgra) stays as it is.

## Tests the lead insists on
- With two very different source pictures, a solid pane gives the same bytes in both, for all presets of the four tones, with lenses and dispersion.
- A hostile table of colours.
Follow the way the existing GPU tests in src/tests draw off screen. What needs a live capture prints SKIP without one. Test files below src/ use .expect(..), not .unwrap() (node scripts/lint-quality.mjs).

Check: `cargo test -p vitrum --lib renderer::`
Expected size: about 50 lines plus tests
