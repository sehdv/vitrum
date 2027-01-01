Goal: a failed attach leaves no handle behind
Owns: src/dcomp.rs, src/tests/selfcheck_dcomp_handle.rs
Proofread: no
Worktree: C:\Users\vsehd\github\vitrum-wt\fix-retry-attach
Read first: src/dcomp.rs, the constructor of DirectCompPresenter and its Drop.
Do not touch: other production files, committed selfcheck_ files, tests/falsifier_* files.

## Facts
- The constructor takes the frame latency waitable handle before CreateTargetForHwnd, CreateVisual, SetContent, SetRoot and Commit. Only Drop of the finished presenter closes it, so each of these failing loses one handle. Measured: 200 failing attaches left 183 handles.

## Behaviour
- No handle is lost on any early return. Least code: take the handle after the last call that can fail, if nothing between needs it; otherwise give it an owner that closes it.
- A successful attach is as before.

## Tests
- Real window of 120 x 80: while one presenter holds it, 100 further attempts fail; the process handle count (GetProcessHandleCount) grows by fewer than 20. It must fail on the present code. Also 50 successful make-and-drop rounds stay under the same bound.
Check: cargo test -p vitrum --lib selfcheck_dcomp_handle
Expected size: about 5 lines plus tests.
Stop rule: report a wrong or unclear spec instead of guessing.
