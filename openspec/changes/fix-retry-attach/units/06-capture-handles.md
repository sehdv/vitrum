# No handle left by a failed attach over the live screen

Goal: a failed attach over the live screen leaves no handle behind on a software adapter either.
Owns: src/wgc.rs
Callers: src/renderer.rs (`GlassRenderer::attach`, only if the order of its steps has to change), src/d3d.rs (only if the cause lies there)

Fault: `keeps_no_handle_of_failed_attempts` in tests/falsifier_pr33_r1_retry.rs fails in CI (Windows Server, software adapter): "picture false: [100, 100, 100, 100, 98] handles per 50 attempts", two per attempt. Over a picture it passes there, and here both pass. Commit d7d789b fixed the same number for the presenter: Windows destroyed a released swap chain only at a flush of its device context, and a refused window now makes no swap chain.

Steps
1. Find what stays: run the failing path on the software adapter here, as src/tests/selfcheck_dcomp_taken.rs does, and count handles. Look at the capture item, frame pool, session, last frame and the device context that nobody flushes, and at each early return.
2. Fix it with the smallest change: release in the right order, close, or flush. Or refuse the window before the capture starts, if that is simpler and loses nothing.
3. If the two handles come from Windows itself without vitrum's code, show it with the bare calls and report that; do not change the locked test.
Tests: a new selfcheck file that counts handles over failed attaches over the live screen on the software adapter, red before and green after.
Check: that test, `cargo test -p vitrum --test falsifier_pr33_r1_retry keeps_no_handle`, `cargo test -p vitrum --lib wgc::`.
Do not touch committed `falsifier_` and `selfcheck_` files. Do not commit. Your STATUS: SPEC starts with the cause and its evidence; a short spec, time matters.
