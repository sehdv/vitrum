# Unit 05: text configuration

Goal: a look's relief and the new preset names survive the text format.
Owns: src/config.rs, tests/selfcheck_surface_config.rs
Callers: none
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-glass-optics
Constraints: Rust edition 2024, no new dependency, clippy runs with -D warnings, every unsafe block has a SAFETY comment, public items have doc comments, non-finite input never reaches the GPU.
Do not touch: any file not under Owns or Callers, committed selfcheck_ tests, files named by other units.
Stop rule: if the spec is wrong or unclear, stop and report; do not guess.

Consumes units 01 and 03.

## Behaviour
- Keys: pattern (name string), pattern_scale, pattern_depth, pattern_angle. The writer emits all four when the pattern is not Smooth and none otherwise, numbers with 3 decimals like the other fields.
- Unknown pattern names and unparsable or non-finite numbers leave the field unchanged. Keys apply in file order after `preset`, like today.
- parse_preset accepts the 13 new presets in snake_case and without underscores.
- Text written by the current version parses to the same look as before.

## Tests required
Round trip for all of GlassPreset::ALL; malformed values table; override of a patterned preset with pattern = "smooth".

Check: cargo test -p vitrum --test selfcheck_surface_config; cargo test -p vitrum --lib config::
