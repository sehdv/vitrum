Goal: a half transparent lens farther from the others than the merge distance looks as it does without merging.
Owns: src/hlsl_sources.rs, src/tests/selfcheck_faint_member.rs
Callers: src/glass_shader.rs (only the #[cfg(test)] #[path] mod line)

Fault: `member_values` (src/hlsl_sources.rs, about line 427) shrinks every member by `(top - opacity) / top * reach`, `top` being the strongest opacity of the whole group, however far away that member is. With merging on, a lens of opacity 0.5 disappears as soon as an opaque lens exists anywhere in the window. specs/liquid-shapes/spec.md says: members farther apart than the merge distance look as without merging.

Behaviour
- Only members near enough to join count for the strongest opacity. With a gap of at least the merge distance a member keeps its full size at its own opacity, exactly as unmerged.
- Near members keep the rule of units/04b: a faint one joins as a small droplet that grows with its opacity. Between the two cases the change is smooth in position and opacity, without a jump.
- Up to 16 members; do not add a loop over pairs for every pixel unless you show that nothing cheaper works. One way to check: weigh each member's opacity by how near it is to the pixel. Propose your rule in the test spec, with the numbers that led to it.
- Update units/04b and the merging lines of design.md to the new rule in plain words.
Cases to try: 40 px lenses at (4, 60) and (134, 60) in 300 x 200, opacities 1 and 0.5, merge 16, 32 and 64; the same moved together step by step; opacity swept from 0 to 1 near and far.
Size: about 10 lines of shader plus tests.

Worktree: `C:/Users/vsehd/github/vitrum-wt/fix-liquid-merge`.
Proof: `tests/falsifier_pr22_r1_liquid.rs`, here none, the finding had no test.
Check: `cargo test -p vitrum --lib selfcheck_faint_member`. Run nothing wider.
Do not touch: `falsifier_` files and committed `selfcheck_` files. If a committed selfcheck test demands the fault, do not work around it: name it with its numbers, the lead changes it. Do not commit.
Stop rule: report a wrong or unclear spec instead of guessing.
Then `cargo test -p vitrum --lib selfcheck_merge::` once.
