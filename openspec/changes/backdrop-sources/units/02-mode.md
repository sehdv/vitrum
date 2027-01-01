Goal: Name the mode without a capture
Owns: src/types.rs, tests/selfcheck_capture_mode_still.rs
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-backdrop-sources
Read first: openspec/changes/backdrop-sources/design.md and specs/backdrop-sources/spec.md.
Do not touch: committed selfcheck_ tests, other production files. In src/lib.rs add only your own lines; other builders do the same.
Stop rule: report a wrong or unclear spec instead of guessing.
Proofread: no

Add the variant `Still` to `CaptureMode` (src/types.rs:25) with the doc: no capture runs, the backdrop is a picture or the app's own texture, and the window stays visible in screenshots. Search src, examples and tests for a match on CaptureMode without a wildcard; report one instead of editing it.

Test: Still differs from both others, prints as "Still", and is Copy.
Check: `cargo test -p vitrum --test selfcheck_capture_mode_still`
Expected size: 4 lines plus a test.
