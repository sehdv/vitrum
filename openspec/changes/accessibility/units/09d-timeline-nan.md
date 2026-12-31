Goal: a timeline never stores a NaN progress.
Owns: src/components/timeline.rs, tests/selfcheck_nan_timeline.rs
Proofread: no
Worktree: C:/Users/vsehd/GitHub/vitrum-wt/feat-accessibility

## Facts
- src/components/timeline.rs:152-157 `x_to_t` checks the pointer x and `width <= 0.0`, but a NaN or infinite `bounds.x` or `bounds.width` gets through, and `on_pointer` (lines 59-72) stores the result.

## Behaviour
- With such bounds a pointer event leaves the stored progress as it was. With finite bounds nothing changes, bit for bit.

## Tests
- A table with NaN, both infinities in each field of the bounds, a press, a move and a release each: the progress stays finite and unchanged.
- An ordinary timeline: positions worked out by hand.

Check: cargo test -p vitrum --test selfcheck_nan_timeline
Do not touch: committed selfcheck_ files, tests/selfcheck_nan_controls.rs. Stop rule: report a wrong or unclear spec instead of guessing.
