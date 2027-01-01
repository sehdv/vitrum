Goal: the renderer does not draw again because of its own present
Owns: src/renderer.rs, src/tests/selfcheck_echo.rs
Worktree: C:/Users/vsehd/github/vitrum-wt/fix-idle-drawing
Needs: unit 01 (src/same_pixels.rs).
Read first: openspec/changes/fix-idle-drawing/proposal.md, design.md, specs; render_frame in src/renderer.rs; src/dirty.rs; C:\Users\vsehd\.claude\reports\vitrum-pr21\231432f\results.md (Q1, Q2).
Do not touch: other production files, committed selfcheck_ files.

## Behaviour
- Only when a new frame alone would cause the draw (static_layout: no bounds change, nothing dirty, no animation) and its changed areas in reach of the window all lie inside the rectangle last presented, the pixels decide: SamePixels::same on the region behind the window with DEFAULT_BLUR_HALO_PX around it (the region dirty_regions_intersect_window tests). Same: return Ok(false), present nothing. Not the same: draw as today.
- A frame without a list of areas (None: possibly dropped frames) is compared too. A list with an area in reach outside the presented rectangle draws at once, without a comparison.
- After every drawn frame the region is kept (SamePixels::keep) from the frame that was drawn, so a real change is always measured against what the user sees. Also when the frame drawn came from last_frame.
- Creating SamePixels or keeping fails: draw as today; the fault is logged once.
- Look at everything that depends on drawn frames (brightness reading in src/engine.rs, frame counter, last_window_rect, last_frame): a skipped echo must leave them as an Ok(false) does today. last_frame must still become the new frame.
- The decision is a small pure function over areas, rectangles and flags, tested on its own.

## Tests the lead insists on
- The pure rule, as a table with hand-worked answers.
- A real window over a still window of the test's own, with deadlines: after the first draws, no frame is presented in the last 2 of 5 seconds, in at least 5 rounds; and a single 1x1 and a 20x20 paint, under the glass and in the margin, leads to a drawn frame in every one of at least 20 rounds. Without capture print SKIPPED to stderr.
- The time render_frame takes for a skipped echo, as a number in the report.

Check: cargo test -p vitrum --lib renderer::
Expected size: about 60 lines plus tests.
Stop rule: report a wrong or unclear spec instead of guessing.
