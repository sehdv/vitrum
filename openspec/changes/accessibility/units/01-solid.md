Goal: Make panes fully solid when transparency is off or high contrast is on
Owns: src/system_prefs.rs, tests/selfcheck_solid_prefs.rs
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-accessibility
Read first: openspec/changes/accessibility/design.md and the matching file under specs/.
Do not touch: committed selfcheck_ tests, other production files. In src/lib.rs, Cargo.toml and ci.yml add only the lines your unit needs.
Stop rule: report a wrong or unclear spec instead of guessing.

## Facts
- effective_look_for_prefs (src/system_prefs.rs:140) returns tint clamped to 0.88..1.0 with frost 0, so up to 12 % of the sharp backdrop shows.
- tests/selfcheck_look_surface.rs and the inline tests expect frost, refraction and dispersion 0 and a tint of at least 0.88. They stay as they are.
- Offscreen GPU tests of the shader: see src/tests/selfcheck_relief.rs for the pattern.

## Behaviour
- high_contrast or !transparency_enabled: tint is 1.0, the rest as today.
- high_contrast: tint_color is the system's window colour and tone fits it (light above half luminance, dark below). SystemGlassPrefs gets a public field `window_rgb: [f32; 3]` for it, read with GetSysColor(COLOR_WINDOW); COLORREF is 0x00BBGGRR. Default: black. Check what colour space tint_color uses and match it.
- Transparency off without high contrast keeps the look's own tint_color.
- Neither: only the tone is resolved, as today.
- Adding a public field breaks struct literals without ..Default::default(): fix the calls in tests that have none, report them.

## Tests the lead insists on
- Every preset times the four combinations of the two settings.
- The spec's checkerboard scenario on the GPU, every preset, in the middle of the pane: all pixels equal within 1/255. If the shader lets something through at tint 1.0, report BLOCKED with the numbers; the shader is not yours.
- High contrast with white, black and a coloured window colour.

Check: `cargo test -p vitrum --test selfcheck_solid_prefs` and `cargo test -p vitrum --lib system_prefs::`. If the GPU test needs crate-private items, put it in src/tests/ like selfcheck_relief.rs and name the command.
Expected size: about 15 lines plus tests.
