Goal: an engine started after another one was dropped does not crash the process.
Owns: src/wgc.rs, tests/selfcheck_second_engine.rs
Worktree: C:/Users/vsehd/GitHub/vitrum-wt/fix-second-engine
Read first: openspec/changes/fix-second-engine/proposal.md

## Facts
- src/wgc.rs `ensure_winrt_initialized` calls `RoInitialize(RO_INIT_MULTITHREADED)` on the calling thread and never undoes it; it runs at the start of each capture.
- Seen: after dropping one GlassEngine and creating a second, the new engine's thread died with 0xc0000005 in `GraphicsCaptureSession::IsSupported`, called from `MonitorCapture::start_for_window`. The cause in the proposal is an inference: prove it first. Reproduce the crash in a child process, then show that keeping the apartment alive ends it.
- `CoIncrementMTAUsage` (feature Win32_System_Com, already on) keeps the multithreaded apartment alive until its cookie is given back. Read its documentation page before using it.
- src/engine.rs has inline tests that create a window and attach an engine; copy their way to build a window.

## Behaviour
- The first `ensure_winrt_initialized` in the process takes one apartment reference and keeps it until the process ends, once and safe with threads that arrive together. A failure of that call is an error like the others there, and a later capture tries again.
- Threads that already have a single-threaded apartment work as before (RPC_E_CHANGED_MODE stays accepted).
- If the crash has another cause, stop and report what you found.

## Tests
- The crash would take the test program down, so the test starts itself as a child process (std::env::current_exe with the exact test name and an environment variable) and checks the exit status. The child runs several rounds: engine, window, attach, wait until it reports a state, drop the engine, wait long enough for its thread to end; the last rounds from another thread, and two engines at once.
- It must fail on the old code; say how often in how many runs.
- Where capture is not available, the child still runs all rounds and exits with 0.

Check: cargo test -p vitrum --test selfcheck_second_engine
No .unwrap() below src/. Do not touch other files. Stop rule: report a wrong or unclear spec instead of guessing.
Size: about 15 lines of code plus the test.
