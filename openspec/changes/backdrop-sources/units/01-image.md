Goal: Hold a picture and work out where it lies
Owns: src/backdrop.rs, tests/selfcheck_backdrop.rs
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-backdrop-sources
Read first: openspec/changes/backdrop-sources/design.md and specs/backdrop-sources/spec.md.
Do not touch: committed selfcheck_ tests, other production files. In src/lib.rs add only your own lines; other builders do the same.
Stop rule: report a wrong or unclear spec instead of guessing.

## Interfaces
Produces, exported from src/lib.rs (module line and use line are yours):
- `pub struct BackdropImage` (Clone, PartialEq; Debug prints only the size): `from_rgba(width: u32, height: u32, rgba: &[u8]) -> Option<Self>`, `from_bgra(..)` same shape, `solid(rgb: [u8; 3]) -> Self` (1x1), `width()`, `height()`, `bgra() -> &[u8]` (tight rows, 4 bytes per pixel, alpha 255).
- `pub enum BackdropArea { Window, Screen(ScreenRect) }` (Copy, PartialEq, Debug, Default = Window).
- `pub fn cover_rect(window: ScreenRect, width: u32, height: u32) -> Option<ScreenRect>`: the screen rectangle the picture covers for BackdropArea::Window.

## Behaviour
- from_* give None when a side is 0 or above 16384 (the Direct3D 11 limit), or the slice length is not width * height * 4. No overflow for any input. Clone must be cheap: the pixels sit in an Arc.
- Semi-transparent pixels are laid over black, because the glass takes the backdrop as solid.
- cover_rect: the smallest rectangle with the picture's aspect ratio that contains the window, centred on it; rounding outwards by at most one pixel and never leaving a window pixel uncovered. None for an empty window or picture. Extreme ratios (1x16384 over 4000x1) must not overflow i32: saturate and still cover.

Check: `cargo test -p vitrum --test selfcheck_backdrop`
Expected size: about 110 lines plus tests. No inline tests in src (CI runs modules by name).
