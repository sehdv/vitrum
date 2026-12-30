# Unit 04: pattern transitions

Goal: changing the pattern of a look fades relief out and in without a jump.
Owns: src/transition.rs, tests/selfcheck_surface_transition.rs
Callers: none
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-glass-optics
Constraints: Rust edition 2024, no new dependency, clippy runs with -D warnings, every unsafe block has a SAFETY comment, public items have doc comments, non-finite input never reaches the GPU.
Do not touch: any file not under Owns or Callers, committed selfcheck_ tests, files named by other units.
Stop rule: if the spec is wrong or unclear, stop and report; do not guess.

Consumes units 01 and 03.

## Behaviour (t = progress 0..1, in LookTransition::current)
- Same pattern on both sides: scale, depth and angle interpolate linearly; the angle takes the shorter way round.
- A side whose bounded depth is 0 counts as Smooth, unless both sides have the same pattern.
- One side Smooth: the other side's pattern, scale and angle hold, its depth fades linearly over the whole transition.
- Two different patterns: first half shows the old one with depth * (1 - 2t), second half the new one with depth * (2t - 1).
- Retargeting in the middle starts from the current relief. The end state equals the target exactly.

## Tests required
Depth changes by a bounded step for every pair in GlassPattern::ALL x ALL; depth 0 at the pattern switch; retarget in mid-flight; other look fields interpolate as before.

Check: cargo test -p vitrum --test selfcheck_surface_transition; cargo test -p vitrum --lib transition::
