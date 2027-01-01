Goal: a calm glass over a resting backdrop comes to rest again.
Owns: src/renderer.rs, src/tests/selfcheck_calm_renderer_rest.rs

Worktree: `C:/Users/vsehd/github/vitrum-wt/feat-backdrop-sense`.

Fault: five tests of `src/tests/selfcheck_calm_renderer.rs` fail with "never rests" (line 341: `render_frame` draws in some tick of every 30 for 20 s), locally and on CI: `hold_freezes_on_the_way_and_a_resize_or_move_jumps_to_the_backdrop`, `a_held_picture_stands_still_until_let_go_or_moved`, `a_calm_window_follows_in_steps_and_then_rests`, `a_new_amount_of_blur_is_reached_on_a_still_backdrop`, `the_calm_glass_shows_what_is_behind_the_window_like_the_live_one`. The first of them also gives at line 544 `(900, 0.0, (120, 80), [32896; 3], [32896; 3])` on CI.
They passed when they were written (commit c75b0a6). Since then 44bdf7e, 001fa0d and d25ea33 merged the branches below (stale backdrop, idle drawing, retry attach) into `src/renderer.rs` and `src/wgc.rs`. Most likely one of those merges broke the rest. Nobody has confirmed the cause yet.

Steps
1. Find the cause first, with evidence: which condition of `render_frame` stays true in each tick (print it in a throwaway run), and which merge brought it. Compare with the branch below (`git diff 001fa0d -- src/renderer.rs`).
2. Your STATUS: SPEC names the cause with file:line, the evidence and the fix.
Behaviour
- Calm glass draws while it follows its backdrop, then rests: no more drawing until the backdrop, the window or the calm values change. Live glass (no calm) is unchanged, also in when it rests.
- What the merged branches brought keeps working: a stale picture is still replaced, an idle window still draws nothing.
Check: `cargo test -p vitrum --lib renderer::selfcheck_calm_renderer`
`src/renderer.rs` has 1498 lines and may not pass 1500: move code out (for example into `src/calm.rs`) only if you must, and say so.
Do not touch: committed `selfcheck_` and `falsifier_` files. Do not commit.
Stop rule: if the cause is in the tests and not in the code, say so with the evidence instead of changing the code.
Size: a few lines.
