Goal: liquid shapes and effects can be set from C
Owns: crates/vitrum-capi/src/extras.rs, crates/vitrum-capi/tests/selfcheck_extras.rs
Callers: crates/vitrum-capi/src/lib.rs (mod line, re-export), crates/vitrum-capi/include/vitrum.h and crates/vitrum-capi/csharp/Vitrum.g.cs (generated, write them with the project's own generator), crates/vitrum-capi/src/looks.rs (doc comments only: where one names a Rust-only item, name the C one)
Worktree: C:/Users/vsehd/github/vitrum-wt/feat-integrations
Read first: openspec/changes/integrations/design.md and specs, crates/vitrum-capi/src/looks.rs (the form to follow: size field first, *_init, checks, result codes), crates/vitrum-capi/tests/selfcheck_bindings.rs (how the generated files are kept equal), src/liquid.rs:17-40 LiquidParams and FrostFade, src/effects.rs:23-40 GlassEffects, GlassEngine::set_liquid and set_effects (src/engine.rs:159-166).
Do not touch: files in src/ of the main crate, committed selfcheck_ files.

## Behaviour
- VitrumLiquid and VitrumEffects: #[repr(C)] with size first, every field of LiquidParams and GlassEffects; an Option becomes a has_ flag plus the values, as looks.rs does it. vitrum_liquid_init and vitrum_effects_init fill in the Rust defaults.
- vitrum_set_liquid(engine, hwnd, *const VitrumLiquid) and vitrum_set_effects(engine, hwnd, *const VitrumEffects) with the checks and result codes of vitrum_set_look: null pointers, a size that is too small or unknown, flags other than 0 and 1, NaN and infinities are handled the same way.
- A program built against the older header keeps working: no existing struct, function or number changes. Raise the ABI version only if design.md says an addition does so.
- No panic crosses the border.

## Tests
- Defaults from C equal the Rust defaults field by field; each field arrives in the Rust value (table: one changed field per row); hostile values and sizes give the same result code as the look functions; the header and the C# file contain the new items and are up to date.

Check: cargo test -p vitrum-capi --test selfcheck_extras (and --test selfcheck_bindings once at the end)
Expected size: about 170 lines plus tests, plus generated files.
Stop rule: report a wrong or unclear spec instead of guessing.
