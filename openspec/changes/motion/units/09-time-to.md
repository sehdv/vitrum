Goal: `Momentum::time_to` passes the lint and its edges are pinned.
Owns: src/momentum.rs
Proofread: no
Worktree: C:/Users/vsehd/github/vitrum-wt/feat-motion

## Facts
- src/momentum.rs:131 `time_to` ends in `.contains(&secs).then(|| (secs - self.elapsed) as f32)`. Clippy (unnecessary_lazy_evaluations, denied in CI) wants `then_some` there. `secs` may be NaN; `contains` is then false and the result None, as before.

## Behaviour
- Replace that one call. Nothing else in the production code changes.

## Tests, inline in the test module of src/momentum.rs (create one if there is none; no .unwrap())
- A table: a position on the way is reached at the time where `position_at` gives it back; the start, now, gives 0; a position behind the start, past the rest position, NaN and both infinities give None; after some steps the time counts from now.

Check: cargo test -p vitrum --lib momentum::
If src/momentum.rs gets its first inline tests, report whether .github/workflows/ci.yml runs `cargo test --lib momentum::`; do not edit it.
Stop rule: report a wrong or unclear spec instead of guessing.
