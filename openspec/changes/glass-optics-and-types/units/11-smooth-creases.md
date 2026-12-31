Goal: Remove the slope jumps of the hammered dents and the seeded bubbles
Owns: src/hlsl_sources.rs, src/tests/selfcheck_relief_creases.rs
Callers: src/glass_shader.rs (the #[path] test module line)
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-glass-optics
Do not touch: committed selfcheck_ tests, other production files, src/look.rs.
Stop rule: when a committed selfcheck_ test fails with this behaviour, stop with STATUS: BLOCKED, name the test and give the numbers. Do not bend the formula around the test. Also report a wrong or unclear spec.

Seen in real-window screenshots of every preset.

## Facts
`cell_slope` returns the raw offset for Hammered, so the slope flips sign where two dents meet: the backdrop is torn into shards with doubled slivers. `bubble_slope` rises to length 1 at the bubble's edge and is 0 outside: bubbles have ragged outlines.

## Behaviour
- Hammered: the offset is scaled down to 0 over a band next to the border between two dents, like the convex branch does with d2 - d1. The dent stays concave, and its middle keeps slope = offset.
- Seeded: the slope still grows from the bubble's centre and returns to 0 at its edge without a jump. Bubble positions, sizes and share of cells stay.
- Seeded: slope = direction * sin(pi r) * radius / 0.28, r from 0 at the centre to 1 at the edge; a small bubble bends less.
- At scale 48 and depth 1 the sample shift of neighbouring pixels differs by less than a quarter of 24 px for Seeded, and by less than 0.55 of the largest shift for Hammered (it was 1.94), also at rotated angles. A softer Hammered seam would fail the committed test hammered_dents_are_concave_and_pebbles_convex, so it stays an open question for the owner.
- Every other pattern stays byte-identical.

Check: `cargo test -p vitrum --lib glass_shader::`.
Expected size: about 10 lines plus tests.
