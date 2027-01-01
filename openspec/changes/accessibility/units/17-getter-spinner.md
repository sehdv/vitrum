Goal: GlassSpinner tells what a screen reader node needs
Owns: src/components/spinner.rs, tests/selfcheck_getter_spinner.rs
Proofread: no
Worktree: C:\Users\vsehd\github\vitrum-wt\feat-accessibility
Read first: src/components/spinner.rs and the nearest committed getter test of unit 07 or 08 in tests/.
Do not touch: other files, committed selfcheck_ files, tests/falsifier_* files. Other builders work in this worktree.

## Behaviour
- New public, #[must_use], documented: `is_active(&self) -> bool`: what set_active last asked for, before any step. It costs no walk over the entries.
- Nothing else changes.

## Tests
- One table: new, after changes by keys and pointer, empty and hostile sizes.
Check: cargo test -p vitrum --test selfcheck_getter_spinner
Expected size: under 10 lines plus tests.
Stop rule: report a wrong or unclear spec instead of guessing.
