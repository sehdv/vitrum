Goal: a movement that only drawing can finish does not keep the worker awake while the window is not drawn.
Owns: src/engine.rs, src/tests/selfcheck_hidden_rest.rs

Fault: in `run_worker` (src/engine.rs, about line 725) a renderer with a moving presence or lens counts as animating, so the worker wakes every 8 ms. The springs move only in `render_frame`, which is not called for a hidden or paused window, so this never ends.

Behaviour
- Only a window that is drawn counts as animating for the pace of the worker. A hidden, minimised or paused one lets it rest as if nothing moved, for presence and for lens springs.
- When the window shows again, the movement goes on from where it stood and comes to its end; the worker wakes for it as fast as today.
- The reported status of such a window stays as it is.
Size: about 5 lines plus tests.

Worktree: `C:/Users/vsehd/github/vitrum-wt/feat-liquid-shapes`.
Proof: `tests/falsifier_pr22_r1_liquid.rs`, here `presence_set_on_a_hidden_window_lets_the_worker_rest`.
Check: `cargo test -p vitrum --lib selfcheck_hidden_rest`. Run nothing wider.
Do not touch: `falsifier_` files and committed `selfcheck_` files. If a committed selfcheck test demands the fault, do not work around it: name it with its numbers, the lead changes it. Do not commit.
Stop rule: report a wrong or unclear spec instead of guessing.
Then `cargo test -p vitrum --test falsifier_pr22_r1_liquid hidden_window` once.
