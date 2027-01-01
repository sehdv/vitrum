Goal: Feed the watches from the captured frames
Owns: src/renderer.rs, src/tests/selfcheck_watch_feed.rs
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-backdrop-sense
Read first: openspec/changes/backdrop-sense/design.md and specs/backdrop-sense/spec.md.
Do not touch: committed selfcheck_ tests, other production files. In src/lib.rs and .github/workflows/ci.yml add only your own lines.
Stop rule: report a wrong or unclear spec instead of guessing.

Needs unit 01 and branch fix/stale-backdrop merged in.

## Interfaces
Produces: `GlassRenderer::set_watch(&mut self, id: WatchId, watch: Option<Watch>) -> bool`, `take_backdrop_events(&mut self) -> Vec<BackdropEvent>`.

## Behaviour
- render_frame notes the changed areas of each new frame, mapped to window px, before any early return. Frames without areas count as Everything. A moved or resized window counts as Everything.
- take_backdrop_events polls at the current time, so Still arrives without a new frame.
- Without watches nothing is mapped.
- The mapping is a pure function with its own tests: monitor at a negative origin, window partly off the monitor, frame size other than the monitor's.

Check: `cargo test -p vitrum --lib renderer::selfcheck_watch_feed`
Expected size: about 50 lines plus tests
