# Proposal

## Why

The rim of the glass bends an already blurred image by about 3 px at most, so frosted looks read as blur with a border and not as glass. Every look is also a smooth pane: there is no fluted, reeded, hammered or other textured glass.

## What Changes

- The rim shows a sharp, compressed image of what lies just outside the shape, bent by the exact Snell deviation, while the interior keeps its frost.
- Samples past the window edge read the captured monitor instead of repeating the window's edge pixels.
- A look can carry a surface relief: a pattern with scale, depth and angle.
- 13 new presets: Fluted, Reeded, CrossReeded, Prismatic, Diamond, Hammered, Pebbled, Seeded, Rain, Antique, Opal, SeaGlass, Cobalt.
- **BREAKING**: `LookParams` and `ResolvedLook` gain a `surface` field; `GlassPreset` gains variants; `GlassConstants` grows from 896 to 912 bytes.
- The README states the real lens limit (16) and component count.

## Capabilities

### New Capabilities
- `glass-optics`: how the glass bends, frosts and samples the backdrop.
- `glass-surfaces`: textured glass patterns, their parameters and the presets that use them.

### Modified Capabilities

None.

## Impact

`src/hlsl_sources.rs`, `src/glass_shader.rs`, `src/look.rs`, `src/transition.rs`, `src/config.rs`, `src/preset_registry.rs`, `src/system_prefs.rs`, new `src/surface.rs`, CI test list, README. No new dependency.
