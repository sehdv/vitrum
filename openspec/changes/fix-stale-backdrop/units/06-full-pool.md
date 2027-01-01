Goal: a change behind the glass that Windows dropped because the frame pool was full still redraws the window
Owns: src/wgc.rs, src/tests/selfcheck_full_pool.rs
The test file is new; declare it in src/wgc.rs with #[cfg(test)] #[path = "tests/selfcheck_full_pool.rs"] mod (check the path relative to the module).
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\fix-stale-backdrop
Read first: openspec/changes/fix-stale-backdrop/proposal.md, specs/backdrop-freshness/spec.md, and C:\Users\vsehd\.claude\reports\vitrum-pr21\231432f\results.md (Q4).
Do not touch: other production files, committed selfcheck_ files, the uncommitted tests/selfcheck_changed_once.rs.

## The fault (measured)
- The capture pool has 2 frames (src/wgc.rs, CreateFreeThreaded) and the renderer always holds one of them (src/renderer.rs:249-250). While the pool is full Windows throws new frames away, and the areas they changed appear in no later list (38 of 38 trials without them being listed: 29 on the branch run, 20 of 20 on main).
- So one paint behind the glass was never seen in 15 of 31 runs.

## Behaviour
- The pool has 3 frames, named in one constant.
- try_latest_frame counts the frames it takes in one call. When that count, plus the one frame a caller may still hold, reaches the pool size, a frame may have been dropped: the returned frame has no list of changed areas (None), which everywhere already means "all of it changed".
- With fewer frames taken, the joined list stays exactly as it is today.
- next_frame is only called while the caller holds no frame; check that, and say in your spec whether it needs the same rule.
- Keep the rule in a small pure function that a test can drive.
- CapturedFrame must be released by the caller only after the new one is taken, as today. If you find that the caller can hold more than one frame, report it.

## Tests the lead insists on
- The pure rule: pool size 3, one held: 0 or 1 taken keeps the list, 2 or more gives None. A list of changes elsewhere plus a possible drop makes dirty_regions_intersect_window true.
- A real capture, with a deadline: hold a frame, paint more often than the pool has room for, then take the latest: either the painted area is in the list or the list is None, in every one of at least 20 rounds. The same rounds with room in the pool must still give a list in most rounds, so that the rule does not switch culling off. A machine without capture must say so in its output instead of passing silently.

Check: cargo test -p vitrum --lib wgc::
Expected size: about 15 lines plus tests.
Stop rule: report a wrong or unclear spec instead of guessing. A fault outside your files: file, line, failing case, then stop.
