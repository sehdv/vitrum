# Fresh watches and busy graphics cards

Goal: a new or resumed watch does not take the glass's own present for a change, and a rest is reported although a newer comparison is open.

- A watch without a copy of its part gets one of the last frame in the same tick (`WatchFeed::keep_missing`), so the next frame is compared, not counted by its listed areas.
- Each comparison remembers when it was made. `Still` is due once one made after the end of the rest has found too few changed pixels; an open answer about a later frame no longer holds it back.
- Limit: the frame of the very tick in which a watch is first seen still counts by its listed areas.

Tests: tests/falsifier_pr34_r2_late.rs (locked), src/tests/selfcheck_late_answer.rs.
