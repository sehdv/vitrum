# Unit 09: showcase by preset name

Goal: the glass showcase can hold one chosen preset on screen.
Owns: examples/m3_glass_showcase.rs
Proofread: no
Callers: none
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-glass-optics
Constraints: Rust edition 2024, no new dependency, clippy runs with -D warnings, every unsafe block has a SAFETY comment, public items have doc comments, non-finite input never reaches the GPU.
Do not touch: any file not under Owns or Callers, committed selfcheck_ tests, files named by other units.
Stop rule: if the spec is wrong or unclear, stop and report; do not guess.

## Behaviour
- An optional first argument is a preset name, looked up with `PresetRegistry::with_builtins().get(name)`; an unknown name prints the valid names to stderr and exits with code 2. An optional second argument is the number of seconds to hold it (default 5, bounded to 1..=60).
- With a name, the window shows that look for the whole time and its lens as today. Without arguments nothing changes.
- The header comment shows one call.

Check: cargo test -p vitrum --example m3_glass_showcase (it compiles the example; there may be no tests to run)
