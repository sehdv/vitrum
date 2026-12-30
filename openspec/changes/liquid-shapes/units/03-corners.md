Goal: Give the pane one radius per corner and lenses a squircle power
Owns: src/hlsl_sources.rs, src/tests/selfcheck_corners.rs
Callers: src/glass_shader.rs (constants field, with_liquid, the #[path] test module line)
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-liquid-shapes
Read first: openspec/changes/liquid-shapes/design.md and specs/liquid-shapes/spec.md.
Do not touch: committed selfcheck_ tests, other production files. Tests build public structs with constructors or ..Default, never with every field listed.
Stop rule: report a wrong or unclear spec instead of guessing.

## Interfaces
Consumes: `GpuLiquid` (units/01), 48 bytes: params = [merge_px, packed mask, lens_corner_power, presence], corner_radii (all -1 = none; order top left, top right, bottom right, bottom left), fade.
Produces: `GlassConstants.liquid: GpuLiquid` between `surface` and `lenses`, set to the default by `build` (signature unchanged); `GlassConstants::with_liquid(self, liquid: GpuLiquid) -> Self`; size 960 bytes, asserted. The cbuffer gets `float4 liquid; float4 corner_radii; float4 frost_fade;` at the same place.

## Behaviour
- Radius of the pane at a point: with corner_radii.x >= 0, the radius of the quadrant the point lies in, at most the smaller half size; else shape_params.x. It is used for the pane's distance, its normal and its drop shadow. The shadow picks the quadrant from its own offset centre.
- The finite differences of the normal must keep the quadrant of the centre pixel for all four samples, or edges between unequal corners get a wrong normal.
- Lens distance and normal use liquid.z as the corner power instead of 2.0. Power 2 stays the circular path.
- With default liquid values every pixel is byte-identical to the image before: pin this first, with textures and lenses on.
- Radii 24, 24, 0, 24: only the bottom right corner is square; the outline has no step on the pane's axes. A radius of 0 has a covered corner pixel.

Check: `cargo test -p vitrum --lib glass_shader::`.
Expected size: about 45 lines plus tests.
