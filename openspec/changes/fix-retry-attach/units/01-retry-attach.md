Goal: a live window whose attach failed gets its glass as soon as an attempt can succeed
Owns: src/engine.rs, src/tests/selfcheck_retry_attach.rs
Worktree: C:\Users\vsehd\github\vitrum-wt\fix-retry-attach
Read first: openspec/changes/fix-retry-attach, src/engine.rs (the Attach arm of handle_cmd with its Err branch near line 615; the worker loop near 400-450 and 528-550, where next_recovery_at is used and failures are counted; publish_snapshot near 764), src/recovery.rs:33-100, src/tests/engine_window.rs, src/tests/engine.rs.
Do not touch: other production files, committed selfcheck_ files, tests/falsifier_* files.

## Facts
- Today the Err branch of Attach keeps the window only if is_recoverable_error(&err) and it is not destroyed. Otherwise it only writes Fallback into the snapshot, so nothing tries again.
- The loop rebuilds a window whose next_recovery_at has passed, with win.options and win.lenses, and waits next_delay_capped(3 s) after a failure, with status Recovering.
- A window can hold one DirectComposition target. A second renderer on it fails with DCOMPOSITION_ERROR_WINDOW_ALREADY_COMPOSED, which is not in the list of is_recoverable_error.

## Behaviour
- Attach fails, window not destroyed: keep it as today's recoverable case does, for every error.
- Status after any failed attempt (the attach and the loop's rebuilds): Recovering if is_recoverable_error says so, else Fallback. One small helper for both places.
- Attach fails, window destroyed: Fallback in the snapshot and no entry, as today.
- Detach, a new attach, hidden windows, shutdown and the delays stay as they are. Say in your test spec what a hidden window in this state does today and keep it.
- Do not change is_recoverable_error: the render path uses it too.

## Tests
- Live, and it must fail on the present code: hold a renderer on an owned test window, attach the same window to an engine, see Fallback, drop the first renderer, see Running without a new attach. Window at most 300 x 200, inside a 1024 x 768 screen. Wait with wait_until, never with a fixed sleep for success.
- Detach during the failing phase: no status, and no renderer after the blocker is gone. Destroy during it: the engine lets go of the window.
- A lens and a look set during the failing phase are there once it runs.
- Table for the status helper: each kind of CaptureError and each listed code.
Check: cargo check --tests -p vitrum, then only your own new tests by name. CI runs everything else.
Expected size: about 20 lines plus tests.
Stop rule: report a wrong or unclear spec instead of guessing.
