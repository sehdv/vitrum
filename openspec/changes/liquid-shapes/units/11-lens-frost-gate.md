Goal: a lens in a look with little frost reads the sharp picture only, as it did before liquid values existed.
Owns: src/hlsl_sources.rs, src/tests/selfcheck_lens_frost_gate.rs
Callers: src/glass_shader.rs (only the #[cfg(test)] #[path] mod line)

Fault: `sample_backdrop` (src/hlsl_sources.rs, about line 188) returns the sharp picture when the look's frost `look_a.x` is at most 0.01. Before, it compared the frost at the pixel. Lenses use 0.18 of the look's frost, so with a look frost between 0.01 and 0.0555 they now mix in some blur. The gate was moved for a reason: presence and the frost gradient must not take a fold past the gate at once.

Behaviour
- The gate compares the frost the area has without presence and gradient: `look_a.x` for the pane, `0.18 * look_a.x` for lenses and merged groups.
- The pane stays as it is, at every presence and gradient. No jump anywhere when presence or the gradient changes.
Size: about 6 lines of shader plus tests.

Worktree: `C:/Users/vsehd/github/vitrum-wt/feat-liquid-shapes`.
Proof: `tests/falsifier_pr22_r1_liquid.rs`, here `a_clear_look_keeps_the_blur_out_of_its_lenses_without_liquid_values`.
Check: `cargo test -p vitrum --lib selfcheck_lens_frost_gate`. Run nothing wider.
Do not touch: `falsifier_` files and committed `selfcheck_` files. If a committed selfcheck test demands the fault, do not work around it: name it with its numbers, the lead changes it. Do not commit.
Stop rule: report a wrong or unclear spec instead of guessing.
Then `cargo test -p vitrum --lib selfcheck_fold` and `cargo test -p vitrum --test falsifier_pr22_r1_liquid a_clear_look`, once each.
