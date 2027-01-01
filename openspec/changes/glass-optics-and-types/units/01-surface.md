# Unit 01: relief type

Goal: a bounded description of textured glass that a look can carry.
Owns: src/surface.rs (new), tests/selfcheck_surface.rs
Callers: src/lib.rs (module line and re-export beside the `shape` ones), .github/workflows/ci.yml (add `cargo test --lib surface::` to the core suite)
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-glass-optics
Constraints: Rust edition 2024, no new dependency, clippy runs with -D warnings, every unsafe block has a SAFETY comment, public items have doc comments, non-finite input never reaches the GPU.
Do not touch: any file not under Owns or Callers, committed selfcheck_ tests, files named by other units.
Stop rule: if the spec is wrong or unclear, stop and report; do not guess.

## Interfaces (produces)
- `#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)] pub enum GlassPattern { #[default] Smooth, Fluted, Reeded, CrossReeded, Prismatic, Diamond, Hammered, Pebbled, Seeded, Rain, Antique }`
- `GlassPattern::ALL: [GlassPattern; 11]` in that order; `pub const fn id(self) -> u32` = position in that order (0..=10), shared with the shader
- `pub const fn name(self) -> &'static str` (snake_case, e.g. "cross_reeded"); `pub fn from_name(&str) -> Option<Self>` (ASCII case-insensitive, also accepts the name without underscores)
- `#[derive(Debug, Clone, Copy, PartialEq)] pub struct SurfaceRelief { pub pattern: GlassPattern, pub scale_px: f32, pub depth: f32, pub angle_deg: f32 }`
- `SurfaceRelief::SMOOTH` = Smooth, 24.0, 0.0, 0.0; Default is SMOOTH
- `pub const fn new(pattern, scale_px, depth, angle_deg) -> Self`
- `pub fn to_gpu(self) -> [f32; 4]` = [id as f32, scale, depth, angle in radians]

## Behaviour
to_gpu bounds: scale 4.0..=400.0 (non-finite: 24.0); depth 0.0..=1.0 (non-finite: 0.0); angle wrapped to 0..360 degrees before conversion (non-finite: 0.0). Smooth, or a bounded depth of 0, gives [0.0, 24.0, 0.0, 0.0] whatever the other fields hold.

## Tests required
Ids are unique and match ALL; every name round-trips; unknown and empty names give None; a table of NaN, both infinities, negative, zero and huge values per field.

Check: cargo test -p vitrum --test selfcheck_surface; cargo test -p vitrum --lib surface::
Expected size: about 120 lines of code.
