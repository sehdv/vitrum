# Unit 07: relief in the shader

Goal: the main surface refracts and lights according to its relief pattern.
Owns: src/hlsl_sources.rs, src/tests/selfcheck_relief.rs (new)
Callers: src/glass_shader.rs (new last-before-lenses field `surface: [f32; 4]` set to the flat value [0, 24, 0, 0] by build(), whose signature stays as it is; new `#[must_use] pub fn with_surface(mut self, surface: [f32; 4]) -> Self`; size assert 912; the `#[cfg(test)] #[path]` module line), src/renderer.rs (chain `.with_surface(self.options.look.surface.to_gpu())` after GlassConstants::build in render_frame)
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-glass-optics
Constraints: Rust edition 2024, no new dependency, clippy runs with -D warnings, every unsafe block has a SAFETY comment, public items have doc comments, non-finite input never reaches the GPU.
Do not touch: any file not under Owns or Callers, committed selfcheck_ tests, files named by other units.
Stop rule: if the spec is wrong or unclear, stop and report; do not guess.

Consumes units 02 and 03. cbuffer field `float4 surface` = pattern id, scale_px, depth, angle in radians, placed before `lenses`.

## Behaviour
`float2 relief_slope(float2 px)`: rotate px (relative to the shape centre) by the angle, q = px / scale, compute a slope s with length at most 1, rotate it back. t(v) = frac(v) * 2 - 1.
- 1 Fluted: s.x = t(q.x) (concave channels)
- 2 Reeded: s.x = -t / sqrt(1 - 0.81 t^2), scaled so |s.x| <= 1 (convex rods)
- 3 CrossReeded: Reeded on both axes
- 4 Prismatic: s.x = a two-sided ridge, sign(t) with a smooth step 0.06 wide at the ridge and valley
- 5 Diamond: q turned 45 degrees, Prismatic on both axes
- 6 Hammered: jittered cells (3x3 search), s = vector to the nearest cell point, concave, 0 at the point
- 7 Pebbled: as 6 but convex and falling to 0 at the cell border
- 8 Seeded: flat, except about one cell in three holds a bubble of radius 0.10 to 0.28 cells; inside it s = offset / radius
- 9 Rain: gradient of smooth value noise with y stretched 6 times
- 10 Antique: gradient of two octaves of smooth value noise
Use: extra sample shift in px = s * depth * min(scale * 0.5, 24), added to the rim shift, total length capped at 24. Relief highlight: add 0.35 * rim_light * depth * pow(saturate(dot(normalize(float3(-s * depth, 1)), normalize(float3(-0.48, -0.78, 0.40)))), 8), minus the value a flat surface has, so depth 0 adds nothing. The hash is written for this project from plain arithmetic; copy no third-party shader code.
Pattern 0 or depth 0 skips all of it behind a [branch] and gives the same pixels as before. Lenses stay smooth.

Also correct one comment in shade_refract: the tangent's limit is sqrt(IOR^2 - 1), not 1 / sqrt(IOR^2 - 1). The code there is right.

## Tests required (rendered on the GPU)
All 11 patterns over a detailed backdrop: pairwise different images; depth 0 equals Smooth byte for byte; output opaque inside the shape; same input gives the same image; angle 90 turns Fluted from vertical to horizontal; scale changes the period; a lens above relief shows no relief; the extreme scales 4 and 400 render.

Check: cargo test -p vitrum --lib glass_shader::
