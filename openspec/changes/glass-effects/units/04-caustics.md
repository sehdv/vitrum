Goal: Draw water light on the pane
Owns: src/hlsl_sources.rs, src/tests/selfcheck_effect_caustics.rs
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-effects
Read first: openspec/changes/glass-effects/design.md and specs/glass-effects/spec.md.
Do not touch: committed selfcheck_ tests, other production files. In src/lib.rs and .github/workflows/ci.yml add only your own lines.
Stop rule: report a wrong or unclear spec instead of guessing.
The test module is declared in src/glass_shader.rs, next to its siblings: add only those three lines there.

Needs unit 03.

## Behaviour
In ps_glass, before the film:
- Water height h(q) = sum of 5 waves a_i cos(k_i . q + m_i * phase + c_i), q = p / caustic_scale_px, directions spread over the circle, wavelengths 0.35 to 1 of the scale, m_i whole numbers from -3 to 3, not 0.
- Brightness b = 1 / max(|det(I - D * Hessian h)|, 0.15), D chosen so that bright lines join into a net.
- g = clamp(b - mean, -0.35, 1.6), with the mean a constant you measure over a large area.
- `col *= 1 + 0.45 * s * g`, then `col += 0.10 * s * max(g, 0)`, s = caustics * presence, then saturate.
- Behind `[branch] if (effect_light.x > 0.0)`; caustics 0 is bit-identical.
- Lines must be smooth: no single-pixel dots, no hard steps between neighbours at scale 140 (state the limit you test).
- Mean of a mid-grey 1024 px pane changes by at most 10 %; same at four phases.
- Phase 0 and phase just under 2 pi differ by at most 1 of 255.
- Render the default scale on a grey backdrop to a PNG outside the repo, look at it, and give its path in the handover. It must look like light on a pool floor: a net of thin bright curves around darker cells.

Check: `cargo test -p vitrum --lib glass_shader::selfcheck_effect_caustics`
Expected size: about 45 lines plus tests
