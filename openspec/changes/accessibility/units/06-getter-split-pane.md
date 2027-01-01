Goal: Let the split pane tell the state that a screen reader needs
Owns: src/components/split_pane.rs, tests/selfcheck_getter_split_pane.rs
Proofread: no
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-accessibility
Read first: openspec/changes/accessibility/design.md, the files under specs/, and src/access.rs.
Do not touch: committed selfcheck_ tests, other production files. In src/lib.rs, Cargo.toml and ci.yml add only the lines your unit needs.
Stop rule: report a wrong or unclear spec instead of guessing.
Files below src/ use .expect(..), never .unwrap(), tests too (node scripts/lint-quality.mjs).

Add `pub fn ratio(&self) -> f32`, `pub fn min_ratio(&self) -> f32`, `pub fn max_ratio(&self) -> f32`: the target ratio (not a spring in motion) and its limits, right at width 0 too. Each with #[must_use] and one line of doc. No other change; use the fields that are there.

Tests: a table over new, the setters, on_key and a few steps, with hostile inputs (NaN, infinities, swapped limits), checking that the getter gives what the control uses.

Check: `cargo test -p vitrum --test selfcheck_getter_split_pane`
Expected size: about 12 lines plus tests
