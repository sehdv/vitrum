# Unit 08: README

Goal: the README states what the code does.
Owns: README.md
Proofread: no
Callers: none
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-glass-optics
Constraints: Rust edition 2024, no new dependency, clippy runs with -D warnings, every unsafe block has a SAFETY comment, public items have doc comments, non-finite input never reaches the GPU.
Do not touch: any file not under Owns or Callers, committed selfcheck_ tests, files named by other units.
Stop rule: if the spec is wrong or unclear, stop and report; do not guess.

Lens limit is 16 (src/lens.rs MAX_LENSES). Component count: count the `pub struct Glass*` components in src/components. Extend the preset table with the 13 new presets from src/look.rs and a pattern column; add one short example that sets a relief. Do not touch the benchmark numbers.

Check: cargo test -p vitrum --doc
