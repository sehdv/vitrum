Goal: Let the chip group tell the state that a screen reader needs
Owns: src/components/chip.rs, tests/selfcheck_getter_chip.rs
Proofread: no
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-accessibility
Read first: openspec/changes/accessibility/design.md, the files under specs/, and src/access.rs.
Do not touch: committed selfcheck_ tests, other production files. In src/lib.rs, Cargo.toml and ci.yml add only the lines your unit needs.
Stop rule: report a wrong or unclear spec instead of guessing.
Files below src/ use .expect(..), never .unwrap(), tests too (node scripts/lint-quality.mjs).

Add `pub fn count(&self) -> usize`, `pub fn is_selected(&self, index: usize) -> Option<bool>` (None past the end) and `pub fn multi_select(&self) -> bool`. Each with #[must_use] and one line of doc. No other change; use the fields that are there. If a getter with the same meaning exists already under another name, add nothing and say so.

Tests: a table over new, the control's own methods, on_key and on_pointer, with hostile inputs (empty list, index past the end, usize::MAX), checking that the getter gives what the control uses.

Check: `cargo test -p vitrum --test selfcheck_getter_chip`
Expected size: about 10 lines plus tests
