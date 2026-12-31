Goal: at presence 1 a fold fades exactly as on a pane without liquid values
Owns: src/hlsl_sources.rs, src/tests/selfcheck_fold_full_presence.rs
Callers: src/glass_shader.rs (only the #[cfg(test)] #[path] mod line)
Worktree: C:/Users/vsehd/github/vitrum-wt/feat-liquid-shapes
Do not touch: other production files, committed selfcheck_ files.

## The fault
src/hlsl_sources.rs:536-560 reads the fold from depth = max(product, 0.55) and multiplies by smoothstep(0, 1, 2.25 * product), product = surface.z * presence. So shallow glass (surface.z below 0.55) differs even at presence 1: src/tests/selfcheck_compiled_widths.rs:643 fails with depth 0.3 (56, wanted 41.5). Presence 1 must change nothing.

## Behaviour
- At presence 1 the fold is the one of the plain formula, smoothstep(0.8, 1.8, ...) of the relief at surface.z, for every depth, and the multiplier is exactly 1.
- Below 1 it falls smoothly to 0 with presence, without a jump, and without the reading itself falling twice (units/09-fold-presence.md says why the floor exists; read it).
- A way that should work, check it: depth = max(product, min(surface.z, 0.55)), multiplier smoothstep(0, 1, presence * max(1, 2.25 * surface.z)). Choose another if a locked test needs it.
- The line "float fold = smoothstep(0.8, 1.8, ..." stays character for character.
- All committed tests of glass_shader:: pass unchanged. If two locked tests contradict each other, stop and report the numbers.
Check: cargo test -p vitrum --lib glass_shader::
Expected size: 3 lines plus tests.
Stop rule: report a wrong or unclear spec instead of guessing.
