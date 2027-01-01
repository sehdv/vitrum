Goal: Add LiquidParams, its bounds and its GPU packing
Owns: src/liquid.rs, tests/selfcheck_liquid.rs
Callers: src/lib.rs (module and re-exports), .github/workflows/ci.yml (add a liquid:: line beside surface::)
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-liquid-shapes
Read first: openspec/changes/liquid-shapes/design.md and specs/liquid-shapes/spec.md.
Do not touch: committed selfcheck_ tests, other production files. Tests build public structs with constructors or ..Default, never with every field listed.
Stop rule: report a wrong or unclear spec instead of guessing.

## Interfaces (produces)
```rust
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FrostFade { pub start: [f32; 2], pub end: [f32; 2] }   // window fractions, 0..1; no frost at start, full at end
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LiquidParams {
    pub merge_px: f32,                  // 0..=64, default 0 (off)
    pub merge_slots: u16,               // bit n = lens slot n, default u16::MAX
    pub lens_corner_power: f32,         // 2..=8, default 2 (circular)
    pub corner_radii: Option<[f32; 4]>, // px: top left, top right, bottom right, bottom left; default None
    pub frost_fade: Option<FrostFade>,  // default None
    pub presence: f32,                  // 0..=1, default 1
}
impl Default for LiquidParams
impl LiquidParams { pub fn sanitized(self) -> Self }
#[repr(C)] #[derive(Debug, Clone, Copy, PartialEq)]
pub struct GpuLiquid { pub params: [f32; 4], pub corner_radii: [f32; 4], pub fade: [f32; 4] } // 48 bytes, asserted
impl LiquidParams { pub fn to_gpu(self, packed_merge_mask: u32) -> GpuLiquid }
impl Default for GpuLiquid // equals LiquidParams::default().to_gpu(0)
```
GpuLiquid.params = [merge_px, packed mask as f32 (at most 65535, exact), lens_corner_power, presence].
corner_radii = the four radii, or all -1.0 for None (the shader then uses the shape's own radius).
fade = [start.x, start.y, g.x, g.y] with g = (end - start) / |end - start|^2, so the shader gets t = dot(uv - start, g). None gives all 0, which the shader reads as no gradient.

## Behaviour
- sanitized: each non-finite scalar takes its default; finite ones are clamped to the range above. A radius that is non-finite becomes 0, negative becomes 0, upper bound 4096. A fade with any non-finite coordinate, or with start and end closer than 0.001, becomes None; finite coordinates are clamped to -4..=4.
- to_gpu sanitizes first, so its output is always finite. sanitized twice equals once.
- finite_or already exists in src/components (used by src/transition.rs); reuse it.

Check: `cargo test -p vitrum --test selfcheck_liquid` and `cargo test -p vitrum --lib liquid::`.
Expected size: about 110 lines plus tests.
