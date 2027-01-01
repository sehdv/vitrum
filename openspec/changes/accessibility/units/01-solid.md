Goal: Decide when a pane must be solid and in which colour
Owns: src/system_prefs.rs, tests/selfcheck_solid_prefs.rs
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-accessibility
Read first: openspec/changes/accessibility/design.md and the matching file under specs/.
Do not touch: committed selfcheck_ tests, other production files. In src/lib.rs, Cargo.toml and ci.yml add only the lines your unit needs.
Stop rule: report a wrong or unclear spec instead of guessing.

## Facts
- At tint 1.0 the look still lets 32 to 52 % of the backdrop through (src/look.rs:455), and lenses sample the backdrop again (src/hlsl_sources.rs:479). A look alone cannot be solid. The shader gets a solid backdrop colour in unit 01b; this unit only decides the colour.
- tests/selfcheck_look_surface.rs locks effective_look_for_prefs and the literals of SystemGlassPrefs. Both stay as they are.

## Produces (exported in src/lib.rs)
- `query_window_rgb() -> [f32; 3]`: GetSysColor(COLOR_WINDOW), 0x00BBGGRR, as sRGB display values 0..1.
- `solid_backdrop_for_prefs(look: LookParams, prefs: SystemGlassPrefs, window_rgb: [f32; 3]) -> Option<[f32; 3]>`

## Behaviour
- High contrast on: Some(window_rgb). It wins over transparency off.
- Transparency off: Some(colour of the look): its tint_color if it has one, else the base colour its resolved tone uses in src/look.rs. Do not repeat constants from look.rs; if they are not reachable, report it.
- Neither: None.
- The result is always finite and within 0..1.
- effective_look_for_prefs keeps its results, bit for bit.

Check: `cargo test -p vitrum --test selfcheck_solid_prefs` and `cargo test -p vitrum --lib system_prefs::`
Expected size: about 30 lines plus tests.
