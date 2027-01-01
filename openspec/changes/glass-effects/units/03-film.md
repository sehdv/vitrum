Goal: Draw a thin film with shifting colours
Owns: src/hlsl_sources.rs, src/tests/selfcheck_effect_film.rs
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-effects
Read first: openspec/changes/glass-effects/design.md and specs/glass-effects/spec.md.
Do not touch: committed selfcheck_ tests, other production files. In src/lib.rs and .github/workflows/ci.yml add only your own lines.
Stop rule: report a wrong or unclear spec instead of guessing.
The test module is declared in src/glass_shader.rs, next to its siblings: add only those three lines there.

Needs unit 02. Declare `cbuffer EffectConstants : register(b1)` with `float4 effect_film; float4 effect_light;` as GpuEffects packs them.

## Behaviour
In ps_glass, on the pane's colour after the absorption tint and before the rim light and the lenses:
- cos_t from Snell with n = 1.33 and sin = 0.9 * edge_t.
- thickness d = film_nm * (1 + film_variation * w(p)), w in -1..1, a sum of three slow sine waves with wavelengths of 90 to 260 px and offsets of whole multiples of the phase.
- R per channel = sin^2(2 pi n d cos_t / lambda), lambda = 630, 532, 465 nm.
- a = film * presence * (0.18 + 0.62 * edge_t^2); per channel `col = lerp(col, 0.75, a * R)`.
- Whole block behind `[branch] if (effect_film.x > 0.0)`.
- film 0: bit-identical output, tested against the same scene drawn before any set_effects.
- Phase 0 and phase just under 2 pi differ by at most 1 of 255 in every pixel.
- Tests render on the GPU as src/tests/selfcheck_rim_optics.rs does, and check colours against a CPU copy of the formula written from this text, at the centre with film_variation 0, for three thicknesses, on black, grey and white.

Check: `cargo test -p vitrum --lib glass_shader::selfcheck_effect_film`
Expected size: about 35 lines plus tests
