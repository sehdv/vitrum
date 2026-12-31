Goal: the engine keeps a renderer that is still waiting for a captured frame
Owns: src/engine.rs, src/tests/selfcheck_first_frame.rs
Worktree: C:/Users/vsehd/GitHub/vitrum-wt/fix-second-engine
Do not touch: other production files, committed selfcheck_ files (tests/selfcheck_second_engine.rs among them; it must pass as it is).

## The fault
src/engine.rs:392-441: the worker calls render_frame with a limit of 20 ms and treats every error alike: it drops the renderer, plans a rebuild and says Recovering. CaptureError::Timeout ("timed out waiting for a captured frame", src/wgc.rs:382) only means that no frame has come yet. On a slow machine the first frame takes longer than 20 ms, so the capture is started over again and again: CI shows 5 to 25 rebuilds per engine, some engines still Recovering after 5 s (tests/selfcheck_second_engine.rs:186 fails there).

## Behaviour
- After Timeout the renderer and its capture stay. The next turn of the loop asks again. The status stays what it was, nothing is counted as drawn, and the log gets no warning per turn.
- When no frame has come for 3 s since the renderer was made or last gave a result, the renderer is dropped and rebuilt as today, with one warning. A result (Ok(true) or Ok(false)) ends the wait.
- Every other error does what it does today.
- The worker must not spin or block other windows: with one window waiting, the others draw at their usual rate, commands are still handled, and stopping the engine is not delayed by more than one turn. Look at how the loop paces itself when a window drew nothing.
- Hidden, moved, re-attached and detached windows behave as today while waiting.

## Tests
- Put the decision in a small pure function and test it with a table (error kind x time waited, at the edges of 3 s).
- The loop itself: if there is no way to make a real renderer time out, add the smallest #[cfg(test)] switch in src/engine.rs that does, and show that 1 s of timeouts makes no new renderer, 3 s makes one, and a frame after 1 s gives a drawn window.
- Must fail on the present code: one of the tests above. Run tests/selfcheck_second_engine.rs once at the end.
- Test windows must fit on a 1024 x 768 screen: CI's is that small.

Check: cargo test -p vitrum --lib engine::
Expected size: about 25 lines plus tests.
Stop rule: report a wrong or unclear spec instead of guessing.
