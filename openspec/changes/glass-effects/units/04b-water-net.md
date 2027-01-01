Goal: Draw the water light as a net of thin curves
Owns: src/hlsl_sources.rs, src/tests/selfcheck_effect_caustics.rs
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-effects
Read first: openspec/changes/glass-effects/design.md, units/04-caustics.md, units/04b-water-sketch.mjs.
Do not touch: committed selfcheck_ tests, other production files. The test module is already declared in src/glass_shader.rs.
Stop rule: report a wrong or unclear spec instead of guessing.
Files below src/ use .expect(..), never .unwrap().

## Facts
- The tree holds an uncommitted first version (`water_light`, `WATER_WAVES`, `WATER_BEND` and the `[branch]` block before the film) with its tests. It draws wide spots instead of thin lines. Replace the light, keep the branch, its place and the tests that still apply.
- The sketch (node) shows the wanted picture: function `light`, with warp 0.12, jit 0.4, k 16, pw 1.6. Light lies on the borders between moving cells.
- `relief_hash` in the shader is the same hash as `H` in the sketch.

## Behaviour
- `water_light(q, phase)` as `light` in the sketch: the warp by four sines, a 3 x 3 cell loop with points that move on small circles (whole turns per phase, direction by hash), then `pow(1.5 * (1 - M / S), 1.6)` with S the sum and M the largest of exp(-16 d).
- g = light - mean, the mean a constant measured over a large area and several phases (about 0.105).
- `col *= 1 + 0.9 * s * g`, then `col += 0.10 * s * max(g, 0)`, s = caustics * presence, then saturate. Fold 0.9 and 0.10 into named constants only if that reads better.
- caustics 0 is bit-identical, as now.
- At scale 140 on grey 128 with caustics 0.6: no step between neighbours over 24, mean within 4 %, at 8 phases or more. Phase 0 and just under 2 pi differ by at most 1 of 255.
- It is a net: at scale 140 the bright pixels (more than a quarter of the largest gain) are a minority, and most of them hang together in one connected area; state the shares you test.

## Tests
Adapt the uncommitted test file: the formula copy, the mean and step limits, the net test. Keep every other behaviour it covers.
Render the default scale on grey and over a photo-like backdrop to PNG files outside the repo, look at them, and give the paths.

Check: `cargo test -p vitrum --lib glass_shader::selfcheck_effect_caustics`
Expected size: about 40 lines in place of the 34 there, plus tests
