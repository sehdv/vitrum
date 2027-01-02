Goal: a calm window follows its backdrop with the chosen delay
Owns: src/renderer.rs, src/tests/selfcheck_calm_renderer.rs
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-backdrop-sense
Read first: openspec/changes/backdrop-sense/design.md and specs, src/calm.rs, backdrop_views and render_frame in src/renderer.rs.
Do not touch: other production files, committed selfcheck_ files.

## Interfaces
Produces GlassRenderer::set_calm(&mut self, calm: CalmParams); same form as set_effects: the same value does nothing, a new one sets dirty.

## Behaviour
- With calm on, the blurred view (or the sharp one when there is no blur pass) goes through CalmPass::run and its result replaces both views of the glass shader. With calm off the pass is not made, not run, and the drawn bytes and the number of frames are as before.
- While CalmPass::is_settling, frames are due without a new captured frame, at the pace of the engine's normal tick: check what is_animating() makes the worker do (8 ms) and whether calm should follow the effects instead (set dirty, is_animating unchanged). Say which and why in your spec. When settled, nothing is drawn.
- The history is reset when what it shows no longer belongs to the window's place: a resize, a jump to another monitor, a solid pane switched on or off, the look going to or from "no blur". A moved window: decide between reset and keeping it, with the reason; the picture must not smear along while dragging.
- hold keeps the picture; a new captured frame then costs no draw. note_new_backdrop is called for each new frame that is drawn into it.
- dt is the time since the last run, bounded so that a long pause does not count as one large step forward unless the pause was real time: say what calm.rs expects.
- src/renderer.rs stays below 1500 lines.

## Tests
- The decision parts (when due, when reset) as small functions or a state struct without a window, like LiquidState and WatchFeed.
- One live renderer over a window of its own that changes once: with calm on, the brightness moves in several steps and ends at the new one, then no frame is drawn; with calm off the first frame shows it. SKIPPED on stderr without capture.

Check: cargo test -p vitrum --lib renderer::
Expected size: about 70 lines plus tests.
Stop rule: report a wrong or unclear spec instead of guessing.
