Goal: a lens with a broken tint number cannot spoil the lens beside it.
Owns: src/lens.rs, tests/selfcheck_lens_tint.rs

Fault: `tint_rgba` goes to the GPU unchecked (src/lens.rs, about line 238). In a merged group a NaN, infinite or huge value spreads into the neighbour.

Behaviour
- On the way to the GPU every part of a tint is finite and within 0.0..=1.0. A value that is not finite makes that lens untinted (all zero); a finite one is clamped. Read how the other lens values are made safe and do it the same way, also for the other parts of a lens that reach the shader, if one of them is unchecked.
- Tints inside the range reach the GPU bit for bit.
Size: about 8 lines plus tests.

Worktree: `C:/Users/vsehd/github/vitrum-wt/feat-liquid-shapes`.
Proof: `tests/falsifier_pr22_r1_liquid.rs`, here `a_broken_tint_stays_in_its_own_lens`.
Check: `cargo test -p vitrum --test selfcheck_lens_tint`. Run nothing wider.
Do not touch: `falsifier_` files and committed `selfcheck_` files. If a committed selfcheck test demands the fault, do not work around it: name it with its numbers, the lead changes it. Do not commit.
Stop rule: report a wrong or unclear spec instead of guessing.
Then `cargo test -p vitrum --test falsifier_pr22_r1_liquid broken_tint` once.
