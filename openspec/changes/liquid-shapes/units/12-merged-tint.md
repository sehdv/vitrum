Goal: a lens without tint joins a tinted one without its unused colour showing.
Owns: src/hlsl_sources.rs, src/tests/selfcheck_merged_tint.rs
Callers: src/glass_shader.rs (only the #[cfg(test)] #[path] mod line)

Fault: `fold_lens` (src/hlsl_sources.rs, about line 436) blends tint colour and tint strength apart. The colour of a lens with strength 0 (black by default) enters the joint at partial strength: a dark band between a clear and a tinted lens.

Behaviour
- The blended colour is weighted by strength, so a colour counts only as much as its lens shows it; the blended strength stays the plain blend. No division by zero where both are 0.
- Two lenses of the same tint and a single lens keep their picture exactly.
Size: about 4 lines of shader plus tests.

Worktree: `C:/Users/vsehd/github/vitrum-wt/fix-liquid-merge`.
Proof: `tests/falsifier_pr22_r1_liquid.rs`, here `a_clear_lens_joins_a_tinted_one_without_a_dark_band` and `the_colour_of_a_clear_lens_never_shows_in_a_merged_shape`.
Check: `cargo test -p vitrum --lib selfcheck_merged_tint`. Run nothing wider.
Do not touch: `falsifier_` files and committed `selfcheck_` files. If a committed selfcheck test demands the fault, do not work around it: name it with its numbers, the lead changes it. Do not commit.
Stop rule: report a wrong or unclear spec instead of guessing.
Then `cargo test -p vitrum --lib selfcheck_merge::` and `cargo test -p vitrum --test falsifier_pr22_r1_liquid clear_lens`, once each.
