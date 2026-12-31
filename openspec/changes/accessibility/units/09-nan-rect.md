Goal: A click on a control whose rectangle has a width and height of NaN does not panic
Owns: src/components/mod.rs, tests/selfcheck_nan_rect.rs
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-accessibility
Read first: openspec/changes/accessibility/design.md, the files under specs/, and src/access.rs.
Do not touch: committed selfcheck_ tests, other production files. In src/lib.rs, Cargo.toml and ci.yml add only the lines your unit needs.
Stop rule: report a wrong or unclear spec instead of guessing.
Files below src/ use .expect(..), never .unwrap(), tests too (node scripts/lint-quality.mjs).

Fault: `UiRect::hit_test` (src/components/mod.rs, `fn hit_test`): `self.width <= 0.0` is false for NaN, so `clamp(0.0, NaN)` panics. `UiRect::new` sanitizes, but the fields are public.

Wanted: a rectangle with any field that is not finite is never hit, and nothing panics. Every other answer of `hit_test` stays exactly the same.

Tests: every combination of NaN, both infinities, 0, a negative and a normal value in the four fields, with points and corner radii that are hostile too; a panic or a hit on a non-finite rectangle fails. A finite rectangle gives the same answers as before (compare with `sdf_rounded_box`-free expectations: corners, edges, centre, just outside). One control as a whole: a press on a `GlassStepper` with such bounds does not panic.

Check: `cargo test -p vitrum --test selfcheck_nan_rect`
Expected size: 3 lines plus tests
