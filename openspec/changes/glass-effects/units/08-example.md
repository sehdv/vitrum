Goal: Show the glass effects in a small example
Owns: examples/m12_effects.rs
Proofread: no
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-effects
Read first: examples/m11_liquid.rs (follow its form exactly: scenes, --scene, exit codes) and src/effects.rs.
Do not touch: production files, other examples, tests.
Stop rule: report a wrong or unclear spec instead of guessing.

A window of about 900 x 600 with the preset Liquid that steps through four scenes of 4 s each, then ends with exit code 0. Each scene prints one line with its name.
1. film: the soap-film colours at the strength of the named preset for it.
2. water: the water light.
3. grain: moving grain.
4. all: the three together.
`--scene <name>` shows only that scene and holds its end state for 10 s, for screenshots; an unknown name lists the names and exits with code 2.
No global state beyond what m10 does, no new dependency, no new helper in src/.

Check: `cargo check -p vitrum --example m12_effects` and `node scripts/lint-quality.mjs`. Do not run it: the artisan does.
Expected size: about 190 lines
