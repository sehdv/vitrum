Goal: Give the effects a value type and a clock
Owns: src/effects.rs, tests/selfcheck_effects.rs
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-effects
Read first: openspec/changes/glass-effects/design.md and specs/glass-effects/spec.md.
Do not touch: committed selfcheck_ tests, other production files. In src/lib.rs and .github/workflows/ci.yml add only your own lines.
Stop rule: report a wrong or unclear spec instead of guessing.
Tests of the clock are inline (`#[cfg(test)]`), since it is not public; add `cargo test --lib effects::` to ci.yml next to its siblings.

New module; copy the form of src/liquid.rs (sanitized, to_gpu, a size assert).

## Interfaces
Produces, all public and re-exported in src/lib.rs unless marked:
- `GlassEffects { film: f32, film_nm: f32, film_variation: f32, caustics: f32, caustic_scale_px: f32, grain_motion: bool, speed: f32 }`, Copy, PartialEq, Debug.
- Default: 0, 420, 0.35, 0, 140, false, 0. Limits: film 0..=1, film_nm 80..=1200, film_variation 0..=1, caustics 0..=1, caustic_scale_px 24..=800, speed 0..=4. Non-finite gives the default.
- Constants PEARL, SOAP_FILM, OIL_SLICK, POOL, FILM_GRAIN, all with speed 0 except FILM_GRAIN's grain_motion; `moving(self, speed) -> Self`; `sanitized(self)`; `is_visible(self) -> bool`; `ALL_NAMED` with names, as presets have.
- `GpuEffects` (repr C, 32 bytes): `film: [film, film_nm, film_variation, phase]`, `light: [caustics, caustic_scale_px, grain_frame, 0]`. Default is all strengths 0.
- pub(crate) `EffectClock`: `step(&mut self, effects: GlassEffects, dt: f32) -> bool` (true when a new picture is due), `gpu(&self, effects) -> GpuEffects`.

## Behaviour
- Phase runs 0..2 pi in 24 s at speed 1, wraps with no loss of the rest, and advances only in steps of 1/30 s of real time. A step is due only when speed > 0 and film or caustics > 0.
- Grain frame 0..=63, one step each 1/12 s, only when grain_motion; not scaled by speed.
- dt negative, NaN or over 0.25 s counts as 0, 0 and 0.25 s. No catch-up burst: at most one due picture per call.
- Nothing moving: always false, and the phase stays where it was.
- Turning movement off keeps the current phase, so the picture does not jump.

Check: `cargo test -p vitrum --test selfcheck_effects`
Expected size: about 170 lines plus tests
