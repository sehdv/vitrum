Goal: Keep the changed areas of frames that a newer frame replaces
Owns: src/wgc.rs, its inline tests
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\fix-stale-backdrop
Read first: openspec/changes/fix-stale-backdrop/proposal.md and specs/backdrop-freshness/spec.md.
Do not touch: other production files, existing tests.
Stop rule: report a wrong or unclear spec instead of guessing.

## The fault
try_latest_frame (src/wgc.rs, "Non-blocking drain") drops every frame but the newest and calls extract_dirty_regions only on that one. Windows reports areas relative to the frame before, so an area that only a dropped frame reported is lost. dirty_regions_intersect_window (src/dirty.rs:44) then says "nothing behind the window changed".

## Behaviour
- The returned frame carries the areas of every drained frame: the older ones first, then its own.
- If any drained frame has no list (None), the result is None. None means "everything changed".
- If two drained frames differ in size, the result is None.
- An empty list joined with a list gives that list. Two empty lists give an empty list, not None.
- One drained frame gives exactly what it gives today, and costs no extra work beyond today's.
- Put the joining rule in a pure private function that a test can call without a capture session. Decide the size rule inside it too.
- next_frame and every other caller of extract_dirty_regions: check whether they drop frames too, and report it.

## Tests the lead insists on
- A table over the joining rule with all cases above, three frames included.
- Together with dirty_regions_intersect_window: older area behind the window, newer area elsewhere gives true. State how it fails with the old rule.

Check: `cargo test -p vitrum --lib wgc::`
Expected size: about 25 lines plus tests.
