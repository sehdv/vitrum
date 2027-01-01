# Unit 02: rim optics

Goal: the rim shows a sharp, outward-refracted image while the interior keeps its frost.
Owns: src/hlsl_sources.rs, src/tests/selfcheck_rim_optics.rs (new)
Callers: src/glass_shader.rs (only a `#[cfg(test)] #[path = "tests/selfcheck_rim_optics.rs"] mod selfcheck_rim_optics;` line; its existing tests stay as they are)
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-glass-optics
Constraints: Rust edition 2024, no new dependency, clippy runs with -D warnings, every unsafe block has a SAFETY comment, public items have doc comments, non-finite input never reaches the GPU.
Do not touch: any file not under Owns or Callers, committed selfcheck_ tests, files named by other units.
Stop rule: if the spec is wrong or unclear, stop and report; do not guess.

## Facts
- `sample_backdrop` clamps to the window (src/hlsl_sources.rs:173) although `sharp_tex` is the whole monitor and `blur_tex` only the window.
- `shade_refract` samples inward and adds frost at the rim (:217, :218). It is used for the main surface and for lenses.
- `edge_t` is 1 at the rim and 0 at the inner end of the bevel.
- Existing GPU test to copy the setup from: `glass_pipeline_renders_frosted_and_liquid_with_lens_on_gpu` in src/glass_shader.rs. GlassPipeline is pub(crate), so the new tests live inside the crate.

## Behaviour
1. Sharp samples: bound the capture UV to half a texel inside 0..1 of sharp_tex, not to the window. Blurred samples keep the 0.001..0.999 window clamp.
2. Displacement, replacing base_shift. With x = min(edge_t, 0.999), n = 1.5:
   slope = x^3 / (1 - x^4)^0.75; sin1 = slope / sqrt(1 + slope^2); cos1 = 1 / sqrt(1 + slope^2); sin2 = sin1 / n; cos2 = sqrt(1 - sin2^2);
   raw = (sin1*cos2 - cos1*sin2) / (cos1*cos2 + sin1*sin2); bend = raw / sqrt(n^2 - 1) * smoothstep(0, 0.25, edge_t);
   shift_px = min(bend * refraction * bevel * 1.4, 24). Direction: +normal (outward).
3. Rim clarity, replacing rim_frost: clarity = 0.9 * edge_t^2 * saturate(refraction * 2.2), applied to the blend weight in sample_backdrop: blend = smoothstep(0, 0.35, frost) * (1 - clarity). Frost itself is not changed, because the blend is already saturated at frost 0.35 and lowering frost would leave the Frosted preset fully blurred at the rim.
4. Dispersion: keep the current per-channel form, but blue moves furthest and red least: factors 1 - disp, 1, 1 + disp for r, g, b, and the largest channel shift also stays within 24 px.
5. Refraction 0 gives no shift and unchanged frost at the rim. Alpha, shadow, highlights, sheen and grain do not change.

## Tests required (rendered on the GPU, pixels read back)
- Sub-rect surface, clear look, refraction 1: a colour that exists only outside the shape appears inside the rim and not at the centre.
- Window as a sub-rect of a larger capture (capture_uv_rect not 0,0,1,1): rim pixels show the colour that lies outside the window.
- Frosted look over 2 px stripes: contrast in the rim band is higher than at the centre; with refraction 0 it is not.
- The stock Frosted preset (frost .72, refraction .38) has more rim contrast than centre contrast.
- Capture edge: a window flush with the capture border renders finite, opaque pixels.
- The compiled shader still builds as ps_5_0.

Check: cargo test -p vitrum --lib glass_shader::
Expected size: about 40 shader lines changed.
