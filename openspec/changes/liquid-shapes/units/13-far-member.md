Goal: a member parked far outside the window does not disturb the other members of a merged group.
Owns: src/hlsl_sources.rs, src/tests/selfcheck_far_member.rs
Callers: src/glass_shader.rs (only the #[cfg(test)] #[path] mod line)

Fault: `fold_lens` blends `lerp(a.dist, b.dist, h)`. When `a.dist` is huge or infinite (corner power 8 overflows from about 65,000 px), the near distance is lost also at full weight, and the whole group vanishes.

Behaviour
- Members at 1e3 to 1e37 px in any direction, in any slot, at corner power 2, 5 and 8, leave the others exactly as if the far one were not set.
- Near members keep their picture exactly. Look at every value that is blended (normal too), not only the distance.
Size: about 4 lines of shader plus tests.

Worktree: `C:/Users/vsehd/github/vitrum-wt/fix-liquid-merge`.
Proof: `tests/falsifier_pr22_r1_liquid.rs`, here `a_member_parked_far_away_leaves_the_others_alone`.
Check: `cargo test -p vitrum --lib selfcheck_far_member`. Run nothing wider.
Do not touch: `falsifier_` files and committed `selfcheck_` files. If a committed selfcheck test demands the fault, do not work around it: name it with its numbers, the lead changes it. Do not commit.
Stop rule: report a wrong or unclear spec instead of guessing.
Then `cargo test -p vitrum --lib selfcheck_merge::` and `cargo test -p vitrum --test falsifier_pr22_r1_liquid parked_far_away`, once each.
