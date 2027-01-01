## Why

Lenses that come close to each other today overlap as separate stickers, every pane corner has the same radius, frost is uniform across a pane, and glass can only appear by fading. Fluid glass joins, varies and materializes.

## What Changes

- Neighbouring lenses of a window can merge into one liquid shape within a chosen distance.
- Lenses can have squircle corners.
- A pane can have a different radius on each corner.
- Frost can rise from clear to full between two points of the pane (progressive blur).
- Glass can materialize: a sprung presence from 0 to 1 scales bending, frost, tint and highlights together instead of fading the image.

All of it lives in one per-window value, `LiquidParams`, whose default draws exactly today's image.

## Capabilities

### New Capabilities
- `liquid-shapes`: merging lenses, corner shapes, frost gradient and presence of a glass window.

### Modified Capabilities

## Impact

New module `src/liquid.rs`; `src/lens.rs`, `src/glass_shader.rs`, `src/hlsl_sources.rs`, `src/renderer.rs`, `src/engine.rs`. `GlassConstants` grows. `LensSpec`, `GlassOptions` and `LookParams` keep their fields, so existing literals compile.
