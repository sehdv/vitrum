Goal: patterned glass splits colours more strongly, as a patch that waits for the owner
Owns: src/hlsl_sources.rs, src/tests/selfcheck_stronger_split.rs
Callers: src/glass_shader.rs (only the #[cfg(test)] #[path] mod line)
Worktree: C:/Users/vsehd/github/vitrum-wt/feat-glass-optics
Do not touch: other production files, committed selfcheck_ files (the owner approved the look; the edits of locked numbers are made with the owner present).

## Behaviour
- float relief_disp = dispersion * 0.25; becomes 0.35. Sample shifts stay capped at 24 px. Check that the compiled shader uses 0.35 as written.
- Smooth panes, lenses and looks without dispersion are byte for byte as before.
- On every pattern the red and blue shift differ by 0.35 of the dispersion rule instead of 0.25; no new hard lines or colour speckles: the measure of selfcheck_soft_folds.rs must not get worse on any pattern it covers.

## Result
- Work on top of the committed state. Expected to fail with your change: only tests that pin 0.25 (src/tests/selfcheck_relief_dispersion.rs around lines 289 and 435, src/tests/selfcheck_relief.rs around line 392). Anything else failing is a stop.
- Then save your complete change as C:\Users\vsehd\.claude\reports\vitrum-pr20\pending\18-stronger-split.patch (new file included), check that it applies on the committed state and on top of 16-preset-numbers.patch and 17b-soft-seams.patch in that order, write 18-locked-edits.md next to it (file, line, old, new, measured reason), and put the worktree back to the committed state of your files.

Check: cargo test -p vitrum --lib glass_shader::
Expected size: one number plus tests.
Stop rule: report a wrong or unclear spec instead of guessing.
