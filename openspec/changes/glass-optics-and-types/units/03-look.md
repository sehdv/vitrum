# Unit 03: relief field and presets

Goal: a look carries a surface relief, and 13 presets use it.
Owns: src/look.rs, tests/selfcheck_look_surface.rs
Callers: src/system_prefs.rs (flattened look gets `surface: SurfaceRelief::SMOOTH`), src/transition.rs (`surface: self.to.surface`; unit 04 replaces it)
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-glass-optics
Constraints: Rust edition 2024, no new dependency, clippy runs with -D warnings, every unsafe block has a SAFETY comment, public items have doc comments, non-finite input never reaches the GPU.
Do not touch: any file not under Owns or Callers, committed selfcheck_ tests, files named by other units.
Stop rule: if the spec is wrong or unclear, stop and report; do not guess.

Consumes unit 01: SurfaceRelief, GlassPattern, SurfaceRelief::to_gpu().

## Interfaces (produces)
- `LookParams.surface: SurfaceRelief` (existing 10 presets: SMOOTH). ResolvedLook does not change: the renderer passes `look.surface.to_gpu()` to the shader constants itself (unit 07)
- GlassPreset variants after WarmAmber: Fluted, Reeded, CrossReeded, Prismatic, Diamond, Hammered, Pebbled, Seeded, Rain, Antique, Opal, SeaGlass, Cobalt; `GlassPreset::ALL: [GlassPreset; 23]` in declaration order

## Values (frost, tint, refraction, dispersion, saturation, rim_light, grain | tint_color | tone | pattern, scale, depth, angle)
- Fluted .18 .16 .60 .20 1.10 .60 .02 | None | Auto | Fluted 28 .70 0
- Reeded .10 .14 .55 .24 1.10 .65 .02 | None | Auto | Reeded 14 .65 0
- CrossReeded .16 .16 .50 .18 1.05 .60 .02 | None | Auto | CrossReeded 18 .60 0
- Prismatic .04 .10 .70 .60 1.20 .80 0 | None | Auto | Prismatic 24 .60 0
- Diamond .06 .12 .62 .36 1.12 .72 .01 | None | Auto | Diamond 32 .60 0
- Hammered .14 .18 .55 .20 1.08 .62 .02 | None | Auto | Hammered 36 .60 0
- Pebbled .28 .22 .45 .14 1.05 .52 .03 | None | Auto | Pebbled 14 .55 0
- Seeded .04 .10 .60 .22 1.06 .62 .01 | None | Auto | Seeded 48 .70 0
- Rain .12 .16 .55 .20 1.08 .60 .02 | None | Auto | Rain 26 .65 0
- Antique .03 .10 .50 .16 1.04 .50 .01 | .90 .95 .88 | Auto | Antique 140 .45 0
- Opal .90 .46 .20 .06 .90 .48 .03 | .96 .95 .97 | Light | SMOOTH
- SeaGlass .66 .36 .34 .12 1.05 .44 .05 | .42 .72 .66 | Auto | SMOOTH
- Cobalt .10 .42 .66 .34 1.30 .66 .01 | .04 .14 .56 | Dark | SMOOTH

## Tests required
The 10 old presets keep every value they have today and stay Smooth; every preset resolves finite and in range; each patterned preset carries its own pattern; high contrast on, and transparency off, give Smooth for every preset.

Check: cargo test -p vitrum --test selfcheck_look_surface; cargo test -p vitrum --lib look::
