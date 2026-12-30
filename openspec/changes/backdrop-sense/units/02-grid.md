Goal: Say what lies behind each part of a window
Owns: src/backdrop_grid.rs, tests/selfcheck_backdrop_grid.rs
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-backdrop-sense
Read first: openspec/changes/backdrop-sense/design.md and specs/backdrop-sense/spec.md.
Do not touch: committed selfcheck_ tests, other production files. In src/lib.rs and .github/workflows/ci.yml add only your own lines.
Stop rule: report a wrong or unclear spec instead of guessing.

New module with no Windows calls. Reuse src/contrast.rs and src/luma.rs for brightness and contrast.

## Interfaces
Produces, public and re-exported in src/lib.rs:
- `GridCell { luma: f32, rgb: [f32; 3], busy: f32 }`, all 0..=1; busy = 2 * standard deviation of the cell's brightness, limited to 1.
- `BackdropGrid`: `COLS = 16`, `ROWS = 9`, `from_bgra(pixels: &[u8], width: u32, height: u32) -> Option<Self>`, `cell(col, row) -> Option<GridCell>`, `mean() -> GridCell`.
- `ink(&self, rect: [f32; 4]) -> Ink` with `Ink { color: [f32; 3], contrast: f32 }`: black or white, whichever has the higher WCAG contrast in the worst cell that the rect touches. rect is x, y, width, height in window fractions.
- `calmest(&self, size: [f32; 2]) -> [f32; 4]`: the place for a panel of that size with the lowest busyness, by whole cells, kept inside the window; ties go to the one nearest the middle, then top left.

## Behaviour
- from_bgra splits any picture of at least 16 x 9 px as evenly as whole px allow; wrong length or smaller gives None.
- ink on a rect outside the window uses the nearest cells; a non-finite rect uses the whole window.
- A tie between black and white gives white.
- The same picture always gives the same answer.

Check: `cargo test -p vitrum --test selfcheck_backdrop_grid`
Expected size: about 150 lines plus tests
