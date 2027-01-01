Goal: at presence 1 a fold fades exactly as on a pane without liquid values.
Owns: src/hlsl_sources.rs, src/tests/selfcheck_fold_full_presence.rs
Callers: src/glass_shader.rs (only the #[cfg(test)] #[path] mod line)

Fault: `ps_glass` reads the fold from `depth = max(product, 0.55)`, `product = surface.z * presence`, and multiplies it by `smoothstep(0, 1, 2.25 * product)`. So glass with `surface.z` below 0.55 gets much more blur even at presence 1 (the Diamond preset, 0.40: up to 86 of 255). Presence 1 must change nothing.

Behaviour
- At presence 1, for every depth, the fold is `smoothstep(0.8, 1.8, ...)` of the relief at `surface.z` itself and the multiplier is exactly 1.
- Below 1 it falls smoothly to 0 with presence, without a jump and without falling twice (units/09-fold-presence.md says why the floor exists).
- `surface.z` from 0.55 up: the picture stays as it is now at every presence.
- A way that should work, check it: `depth = max(product, min(surface.z, 0.55))`, multiplier `smoothstep(0, 1, presence * max(1, 2.25 * surface.z))`.
- The line "fold = smoothstep(0.8, 1.8, ..." stays character for character.
Size: 3 lines of shader plus tests.

Worktree: `C:/Users/vsehd/github/vitrum-wt/feat-liquid-shapes`.
Proof: `tests/falsifier_pr22_r1_liquid.rs`, here the tests with `folds_as_before` or `folding_as_before` in the name.
Check: `cargo test -p vitrum --lib selfcheck_fold`. Run nothing wider.
Do not touch: `falsifier_` files and committed `selfcheck_` files. If a committed selfcheck test demands the fault, do not work around it: name it with its numbers, the lead changes it. Do not commit.
Stop rule: report a wrong or unclear spec instead of guessing.
Then `cargo test -p vitrum --lib selfcheck_presence` and `cargo test -p vitrum --test falsifier_pr22_r1_liquid fold`, once each.
