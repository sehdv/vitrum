# Unit 10: benchmark by preset name

Goal: the frame-time benchmark can measure one chosen preset.
Owns: examples/bench_glass.rs
Proofread: no
Callers: none
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-glass-optics
Constraints: Rust edition 2024, no new dependency, clippy runs with -D warnings, every unsafe block has a SAFETY comment, public items have doc comments, non-finite input never reaches the GPU.
Do not touch: any file not under Owns or Callers, committed selfcheck_ tests, files named by other units.
Stop rule: if the spec is wrong or unclear, stop and report; do not guess.

## Behaviour
- An optional first argument is a preset name, looked up with `PresetRegistry::with_builtins().get(name)`; an unknown name prints the valid names to stderr and exits with code 2.
- Without arguments the benchmark measures Frosted exactly as today, with the same output format; with a name, the output names the preset.

Check: cargo test -p vitrum --example bench_glass (it compiles the example; there may be no tests to run)
