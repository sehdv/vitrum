# Design

## Context

- The sharp texture is the whole captured monitor; `capture_uv` selects the window (`src/renderer.rs` render_frame). The blur texture covers only the window.
- The main bevel is 6 to 14 px (`src/shape.rs`), a lens bevel at most 24 px. Dirty-region culling assumes a 32 px halo (`src/dirty.rs:7`).
- CI runs unit tests by module name, so a new module needs its own line in `ci.yml`.

## Goals / Non-Goals

**Goals:** visible lensing at the rim; ten textured patterns; no new pass, texture or dependency.

**Non-Goals:** lens merging, per-corner radii, progressive blur, animated effects.

## Decisions

1. **Outward displacement.** The rim compresses its surroundings, which is how the reference material is documented. Inward sampling magnifies the interior and cannot show anything outside.
2. **Exact Snell instead of `slope * (1 - 1/n)`.** The exact form is bounded by sqrt(n^2 - 1), so it needs no clamp at the rim.
3. **24 px displacement cap**, under the 32 px culling halo, so a change outside the window that is visible in the rim always triggers a redraw.
4. **Relief as an analytic slope field**, evaluated per pixel. A normal-map texture would need another resource and would blur when scaled.
5. **Relief lives in the look**, so presets, transitions, text config and accessibility handling cover it without a second path.
6. **Lenses stay smooth.** They float above the pane and carry controls that must stay legible.

## Risks / Trade-offs

- [More work per pixel] -> relief sits behind a branch that Smooth skips; frame time is measured before and after.
- [Existing looks change visibly at the rim] -> intended; before and after screenshots are reviewed.
- [Text over deep relief is harder to read] -> bounded depth, and accessibility settings force Smooth.
