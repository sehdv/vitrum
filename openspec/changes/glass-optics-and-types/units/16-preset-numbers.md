Goal: cobalt and sea glass are more strongly coloured and diamond bends less.
Owns: src/look.rs, tests/selfcheck_look_surface.rs, tests/selfcheck_preset_strength.rs
Worktree: C:/Users/vsehd/github/vitrum-wt/feat-glass-optics

## Facts
- src/look.rs:306 Diamond: `SurfaceRelief::new(GlassPattern::Diamond, 32.0, 0.60, 0.0)`.
- src/look.rs:390 SeaGlass: tint 0.36. src/look.rs:402 Cobalt: tint 0.42, tint_color [0.04, 0.14, 0.56].
- tests/selfcheck_look_surface.rs, `TABLE`, lists the same numbers. It is a committed selfcheck_ file; the owner allowed changing exactly these numbers in the rows Diamond, SeaGlass and Cobalt. Nothing else in it changes.

## Behaviour
- Diamond: depth 0.60 -> 0.40. Its pattern, scale and angle stay.
- SeaGlass: tint 0.36 -> 0.50.
- Cobalt: tint 0.42 -> 0.58, tint_color -> [0.02, 0.10, 0.52].
- Every other number of every preset stays.
- If README.md or a doc comment states one of the old numbers, report the line; do not edit it.

## Tests in the new file
- Over a mid-grey and a white backdrop, the resolved tint moves the backdrop colour of cobalt towards blue and of sea glass towards green by more than the old numbers did (write the old numbers in the test), using `LookParams::resolve` and a plain mix written in the test.
- Diamond still has a visible pattern (depth > 0.2) and text drawn over cobalt keeps the tone it had (ToneMode::Dark).

Check: cargo test -p vitrum --test selfcheck_look_surface --test selfcheck_preset_strength
Do not touch: src/hlsl_sources.rs, src/tests/, any other committed selfcheck_ file.
Stop rule: report a wrong or unclear spec instead of guessing.
Size: about 5 changed lines of code, 6 changed test lines, one small new test file.
