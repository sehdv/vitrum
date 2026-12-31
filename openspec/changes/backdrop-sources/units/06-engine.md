Goal: Keep the glass when capture is impossible
Owns: src/engine.rs, tests/selfcheck_fallback_image.rs
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-backdrop-sources
Read first: openspec/changes/backdrop-sources/design.md and specs/backdrop-sources/spec.md.
Do not touch: committed selfcheck_ tests, other production files. In src/lib.rs add only your own lines; other builders do the same.
Stop rule: report a wrong or unclear spec instead of guessing.
Needs: unit 05b (GlassRenderer::attach_image), which is in. src/engine.rs must stay below 1500 lines (1339 now), so put tests in their own files (tests in src/tests/ with a #[path] mod line are fine too).
Check as well that the brightness reading (sample_tiny_backdrop_bgra, src/engine.rs) copes with a sample larger than 64 bytes, which a shrunk picture without blur gives.

## Interfaces
Produces on GlassEngine: `set_fallback_image(&self, image: Option<BackdropImage>)`, `attach_image(&self, hwnd: Hwnd, image: BackdropImage, area: BackdropArea, options: GlassOptions)`.

## Behaviour
- Attach fails with an error that is not recoverable (src/engine.rs:511-540): with a fallback picture set, attach the picture (area Window) and report Running; without one, Fallback as before. An invalid or destroyed window stays Fallback.
- Setting a fallback picture later reaches windows that failed before only when they are attached again. Say so in the doc.
- A window attached with a picture keeps it through hide and show, a monitor change and recovery: these rebuild the renderer today with GlassRenderer::attach (src/engine.rs:306, :327), so the source must be kept with the window.
- Everything else works on such a window: looks, lenses, cursor, vibrancy reading.

Check: `cargo test -p vitrum --test selfcheck_fallback_image`
Expected size: about 80 lines plus tests.
