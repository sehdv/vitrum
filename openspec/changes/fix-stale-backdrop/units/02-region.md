Goal: Read the brightness behind the window when a look has no blur
Owns: src/renderer.rs, tests/selfcheck_reading_region.rs
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\fix-stale-backdrop
Read first: openspec/changes/fix-stale-backdrop/proposal.md and specs/backdrop-freshness/spec.md.
Do not touch: other production files, existing tests.
Stop rule: report a wrong or unclear spec instead of guessing.

## The fault
sample_tiny_backdrop_bgra (src/renderer.rs:273) reads 4x4 pixels in the middle of the smallest blur level. With zero blur passes there is no level and it reads the middle of the whole captured monitor frame, wherever the window is.

## Behaviour
- Without a blur level: read 4x4 pixels in the middle of the part of the frame behind the window, cut to the monitor (crop_screen_rect_to_texture in src/types.rs does the mapping).
- A window that is completely off the captured monitor gives None.
- A part smaller than 4 pixels in one direction is read at its real size.
- With a blur level nothing changes.
- Put the choice of the region in a pure function that a test can call without a window.

## Tests the lead insists on
- A table: window in each corner, partly off each edge, fully off, 1 pixel wide, frame size different from the monitor size (scaled). The region always lies inside both the frame and the window's part.
- Same result as today for a window that fills the monitor.

Check: `cargo test -p vitrum --test selfcheck_reading_region` and `cargo test -p vitrum --lib renderer::`. If the pure function has no reason to be public, put the tests inline and leave the extra file out.
Expected size: about 20 lines plus tests.
