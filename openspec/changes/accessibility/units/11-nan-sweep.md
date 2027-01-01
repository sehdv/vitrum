Goal: A test that finds every control which a non-finite rectangle still breaks
Owns: tests/selfcheck_nan_controls.rs
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-accessibility
Read first: openspec/changes/accessibility/design.md, the files under specs/, and src/access.rs.
Do not touch: committed selfcheck_ tests, other production files. In src/lib.rs, Cargo.toml and ci.yml add only the lines your unit needs.
Stop rule: report a wrong or unclear spec instead of guessing.
Files below src/ use .expect(..), never .unwrap(), tests too (node scripts/lint-quality.mjs).

No production file: this unit only finds. Since units 09 and 10 `UiRect::hit_test` is never true for a non-finite rectangle and the range slider cleans its track.

Drive every control in src/components/ that takes a `UiRect` (and has on_pointer or on_key) with rectangles built as struct literals with NaN, infinities and huge values in each field, through press, drag, release, keys and step. Wanted: no panic; every value a public getter gives stays finite; every lens it draws has finite fields. Suspects by reading: timeline (divides by its bounds), compare_slider:39, context_bar:154, contrast_slider:64, dock:140, pagination:159, slider:127, split_pane:170, switch:140, volume_hud:139.

Keep the passing controls in one table. Put each control that fails in a second table of known faults with what happens (panic, non-finite value, non-finite lens) and report them; the lead makes one unit per control. A fault that needs a value like f32::MAX is listed apart.

Check: `cargo test -p vitrum --test selfcheck_nan_controls`
Expected size: tests only
