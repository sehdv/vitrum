Goal: Show the liquid shapes in a small example
Owns: examples/m11_liquid.rs
Proofread: no
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-liquid-shapes
Read first: examples/m10_full_showcase.rs (window, message pump, engine, how it ends by itself) and src/liquid.rs.
Do not touch: production files, other examples, tests.
Stop rule: report a wrong or unclear spec instead of guessing.

A window of about 900 x 600 with the preset Liquid that steps through five scenes of 3 s each, then ends with exit code 0. Each scene prints one line with its name.
1. merge: two round lenses that move together until they join (merge_px 40), then apart.
2. corners: pane radii 80, 12, 80, 12 and lens_corner_power 5.
3. frost: a frost gradient from clear at the top to full at the bottom.
4. fade out: presence 1 to 0 by the engine's own spring.
5. fade in: presence 0 to 1.
`--scene <name>` shows only that scene and holds its end state for 10 s, for screenshots; an unknown name lists the names and exits with code 2.
No global state beyond what m10 does, no new dependency, no new helper in src/.

Check: `cargo check -p vitrum --example m11_liquid` and `node scripts/lint-quality.mjs`. Do not run it: the artisan does.
Expected size: about 170 lines
