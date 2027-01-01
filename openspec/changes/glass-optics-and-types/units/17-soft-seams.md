Goal: the seams between hammered dents are softer.
Owns: src/hlsl_sources.rs, src/tests/selfcheck_relief.rs, src/tests/selfcheck_relief_creases.rs, src/tests/selfcheck_soft_seams.rs
Callers: src/glass_shader.rs (only the `#[cfg(test)] #[path] mod` line for the new test file)
Worktree: C:/Users/vsehd/github/vitrum-wt/feat-glass-optics

## Facts
- src/hlsl_sources.rs:252 `return nearest * smoothstep(0.0, 0.12, d2 - d1);` is the slope of a hammered dent; it falls to 0 over the last 0.12 cells before the seam. Line 254 is the pebbled one and already uses 0.25.
- src/tests/selfcheck_relief_creases.rs:17 `const BAND: f32 = 0.12;` and src/tests/selfcheck_relief.rs:633 `(GlassPattern::Hammered, 0.0..=2.0, 0.8)` pin the old seam. Both files are committed selfcheck_ files. The owner allowed changing exactly these two numbers, the first to the new width and the second to 0.65. Nothing else in them changes.
- A real window at preset `hammered` (scale 36, depth 0.60) shows straight 1 px lines torn at the seams.

## Behaviour
- The hammered taper is 0.25 cells wide instead of 0.12. The middle of a dent keeps its slope exactly. Pebbled, seeded and every other pattern render byte for byte as before.
- The line `float fold = smoothstep(0.8, 1.8, ...)` (soft folds) stays as it is, character for character.

## Tests in the new file
- Along a line across the seams at scale 36 and depth 0.60, the largest step of the sample shift between neighbouring pixels is lower than with the old width (get the old shader by replacing the new number in the source text with 0.12, and assert that the replacement changed the text once).
- Hammered middles (gap >= 0.25) are equal under both widths; all other patterns are equal in every pixel.

Check: cargo test -p vitrum --lib glass_shader::
Stop rule: if any test other than the two named numbers fails, stop and report it with its numbers. Do not edit it.
Size: 1 changed line of code, 2 changed test numbers, one small new test file.
