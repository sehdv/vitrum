Goal: src/engine.rs is below 1500 lines again
Owns: src/engine.rs, src/tests/engine.rs
Worktree: C:/Users/vsehd/GitHub/vitrum-wt/feat-backdrop-sources
Do not touch: anything else, committed selfcheck_ files among it.

## Behaviour
- Move the body of the inline "mod tests" at the end of src/engine.rs (about line 1059) to src/tests/engine.rs, declared as #[cfg(test)] #[path = "tests/engine.rs"] mod tests; as the lines above it do. One indent less, not one other character changed: names, order, comments and asserts stay. Paths of nested modules and visibility (super::) must keep working.
- cargo test -p vitrum --lib engine:: lists the same test names before and after (compare the two lists with -- --list) and passes.
- Show that only indentation changed: compare both versions with whitespace removed.
- src/engine.rs ends below 1100 lines; node scripts/lint-quality.mjs and cargo fmt --check pass.
Expected size: a move.
