# Measurement: why does glass over a still screen keep drawing?

Seen in tests/selfcheck_changed_once.rs (uncommitted): an engine over windows that never change drew about 15 frames a second for as long as it ran. Expected: none (src/renderer.rs:259 and :267 skip a frame without changes behind the window).

Suspicion, not proved: each present of the glass window gives a new captured frame whose list of changed areas holds the glass window itself, although it is excluded from the capture.

Questions
1. For 10 s over a still window, per captured frame: time, number of areas, each area next to the glass window's rectangle, whether the engine drew because of it, and what else made it draw (its own dirty flag, an animation, new bounds).
2. The same with the glass window attached but nothing presented (hold back presents after the first 2 s): do frames stop?
3. The same for both ways to exclude the window (CaptureMode, src/types.rs) and on main (da3706a).
4. Pool of 2 with one frame held for 200 ms while a small area changes: does the next frame's list contain the area of a frame Windows never delivered? (task 2.2)

Only temporary instrumentation in a scratch worktree; nothing of it is committed.
