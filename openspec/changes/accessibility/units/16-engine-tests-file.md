Goal: src/engine.rs is below 1500 lines again
Owns: src/engine.rs, src/tests/engine.rs
Worktree: C:/Users/vsehd/GitHub/vitrum-wt/feat-accessibility
Do not touch: anything else, committed selfcheck_ files among it.

## Behaviour
- Move the body of the inline "mod tests" at the end of src/engine.rs to src/tests/engine.rs, declared as #[cfg(test)] #[path = "tests/engine.rs"] mod tests; at the same place. One indent less, nothing else changed except what cargo fmt demands: names, order, comments and asserts stay.
- cargo test -p vitrum --lib engine:: lists the same test names before and after (-- --list) and passes. Show with a whitespace-free comparison that only cargo fmt's rewraps differ.
- node scripts/lint-quality.mjs and cargo fmt --check pass.
Expected size: a move.
