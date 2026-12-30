# Unit 06: built-in preset names

Goal: the registry offers the 13 new presets by name.
Owns: src/preset_registry.rs, tests/selfcheck_preset_registry.rs
Callers: none
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-glass-optics
Constraints: Rust edition 2024, no new dependency, clippy runs with -D warnings, every unsafe block has a SAFETY comment, public items have doc comments, non-finite input never reaches the GPU.
Do not touch: any file not under Owns or Callers, committed selfcheck_ tests, files named by other units.
Stop rule: if the spec is wrong or unclear, stop and report; do not guess.

Consumes unit 03. Names follow the existing entries (src/preset_registry.rs:23).

## Tests required
All 23 presets are found by name and equal LookParams::from_preset; the 10 old names still resolve; a user preset can still replace a built-in.

Check: cargo test -p vitrum --test selfcheck_preset_registry; cargo test -p vitrum --lib preset_registry::
