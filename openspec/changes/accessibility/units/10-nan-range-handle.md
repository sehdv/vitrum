Goal: A press on a range slider whose track has a NaN field never puts NaN into a handle
Owns: src/components/range_slider.rs, tests/selfcheck_nan_range_handle.rs
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-accessibility
Read first: openspec/changes/accessibility/design.md, the files under specs/, and src/access.rs.
Do not touch: committed selfcheck_ tests, other production files. In src/lib.rs, Cargo.toml and ci.yml add only the lines your unit needs.
Stop rule: report a wrong or unclear spec instead of guessing.
Files below src/ use .expect(..), never .unwrap(), tests too (node scripts/lint-quality.mjs).

Fault: `hit_track` cleans its own copy of the track, so a press can land, but `x_to_t` then uses the raw `track.x` and `track.width` and can set a handle to NaN (src/components/range_slider.rs, `fn x_to_t` and `fn hit_track`).

Wanted: `range()` always gives finite values within the limits. A press that lands on such a track moves the handle by the same cleaned rectangle that decided the hit. Use one cleaned track for both; do not add a second rule.

Tests: hostile tracks (NaN, infinities, zero and negative width) times press, drag, release and keys; `range()` stays finite, ordered and at least `min_gap()` apart. With a normal track everything stays as it was.

Check: `cargo test -p vitrum --test selfcheck_nan_range_handle`
Expected size: 5 lines plus tests
