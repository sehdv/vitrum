# A waiting window shown again

Goal: a window that waits for its next attempt reads as what it is soon after it is back in sight.
Owns: src/engine.rs

## Fault
`run_worker` gives a window out of sight the status `Paused(..)`. Once it is back in sight but its
`next_recovery_at` lies ahead, the loop skips it and leaves the old `Paused`, for up to 3 s.

## Wanted
- While it waits in sight, it reads `Fallback` or `Recovering`: the value its last failed attempt
  gave it. A window that had glass reads `Recovering`, whatever the error.
- Out of sight it reads `Paused` as before; attempts, delays and everything else stay the same.
- Smallest change that does it; `src/engine.rs` stays under 1500 lines.

## Proof
- `cargo test -p vitrum --test falsifier_pr33_r1_retry` (two tests are red now, all must pass;
  these tests are locked).
- `cargo test -p vitrum --lib selfcheck_retry`.
- One new case in `src/tests/selfcheck_retry_status.rs` or a new selfcheck file beside it.
- Run only these tests. CI runs the rest.
