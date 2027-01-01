Goal: a mini player never keeps a NaN progress.
Owns: src/components/mini_player.rs, tests/selfcheck_nan_mini_player.rs
Proofread: no
Worktree: C:/Users/vsehd/GitHub/vitrum-wt/feat-accessibility

## Facts
- src/components/mini_player.rs:21: `GlassMiniPlayer::new` cleans progress with `clamp` alone, and `clamp` lets NaN through. The other controls use `finite_or` first (src/components/mod.rs).

## Behaviour
- NaN and both infinities give 0.0, in `new` and in every other place in the file that stores a progress from outside. Finite values behave as before.

## Tests
- A table over NaN, both infinities, -1, 0, 0.5, 1, 2 for each way to set the progress; the stored value and every lens or rect of the control are finite.

Check: cargo test -p vitrum --test selfcheck_nan_mini_player
Do not touch: committed selfcheck_ files. Stop rule: report a wrong or unclear spec instead of guessing.
