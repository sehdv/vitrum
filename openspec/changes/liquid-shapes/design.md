## Context

One pixel shader draws the pane and up to 16 lenses in a loop (`src/hlsl_sources.rs`, `ps_glass`). `LensSpec {` literals exist all over the components, so new fields there are ruled out. `GlassConstants::build` keeps its signature; extra data goes through `with_*` methods.

## Decisions

1. **One value per window.** `LiquidParams` is separate from `GlassOptions` and `LookParams`; both are built field by field by applications.
2. **Merging by polynomial smooth minimum.** For lens fields a (so far) and b (next): h = clamp(0.5 + 0.5 (a - b) / k, 0, 1); field = lerp(a, b, h) - k h (1 - h). The gradient of this field is exactly lerp(grad a, grad b, h), so normals need no extra samples. The blended normal is divided by max(length, 0.25): its length falls to 0 on the line midway between two lenses, and this fades the bend there instead of drawing a crease.
3. **A group is a set of slots.** `merge_slots` is a bit mask, because a thumb on a track must stay a separate layer. The group is drawn where its first member stands in slot order; other lenses keep their order.
4. **Fading lenses grow.** A member fainter than the strongest one joins as a smaller droplet that reaches its full size at equal opacity, so nothing jumps when it appears. The opacity at a pixel is the larger of the blended opacity and each member's own opacity times its own coverage.
5. **Frost gradient reuses the sharp-to-blurred blend.** The pyramid keeps only its strongest level (`src/blur.rs`), a second level costs a pass. Revisit if the screenshots show ghosting.
6. **Presence scales optics, not alpha.** At 0 the window is fully transparent, which looks the same as undistorted backdrop and has no capture delay.

## Risks

- Shader cost of merging: only paid when the distance is above 0. Measured before and after.
- Merged outlines bulge by at most k/4 between members; the sample shift stays capped at 24 px.
