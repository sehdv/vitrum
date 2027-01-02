# A late answer is not a change

Goal: watches, calm glass and the grid come to rest also where the graphics card answers a comparison late.
Owns: src/backdrop_feed.rs, src/same_pixels.rs
Callers: src/renderer.rs (only the calls; 1479 lines, limit 1500), src/renderer_sense.rs

Worktree: `C:/Users/vsehd/github/vitrum-wt/feat-backdrop-sense` (your change from unit 33 is in it, with the calm fixes of unit 34).

Fault, in CI (Windows Server, software adapter, head ebde84c): `keeps_our_own_presents_and_the_other_half_unheard`: "our own presents count as changes in every round"; `changes_that_look_like_our_own_present_reach_watch_calm_and_grid`: "never rests before 1". I infer, not proven: the count does not answer within the wait of `same_pixels`, no answer counts as a change, the glass draws or the watch wakes, its present brings the next frame, and so on for ever.

Behaviour
- A comparison whose answer is late stays open: its query is asked again in the following ticks, also in ticks without a new frame, without waiting longer in any tick than today. The answer decides then; until it is here nothing counts as a change and a watch is not reported as `Still` either.
- A frame that arrives while an answer is open is not lost: its own comparison follows after the answer.
- An answer that never comes, a failed query or a lost device still counts as a change, once, after a bounded time (about 1 s).
- No blocking wait beyond today's. Nothing open, nothing on: no extra work.
- Committed tests that state "no answer counts as a change at once" may change in selfcheck_watch_count.rs, selfcheck_watch_listed.rs and selfcheck_watch_without_list.rs; name the lines.
Tests: a new selfcheck file, with a comparison that answers late (a test seam in same_pixels is fine) after 1, 3 and never; and on the software adapter with a real texture if you can force it: glass that presents every tick comes to rest and a real change is still counted.
Check: `cargo test -p vitrum --lib selfcheck_watch`, `cargo test -p vitrum --lib same_pixels`, `cargo test -p vitrum --test falsifier_pr34_r1_sense -- keeps_our_own changes_that_look`.
Do not touch `falsifier_` files. Do not commit. A short STATUS: SPEC that says first whether the cause above is right.
