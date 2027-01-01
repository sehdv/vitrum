Goal: Say in the doc comment that dispersion also follows the surface pattern
Owns: src/look.rs
Proofread: no
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-glass-optics

src/look.rs:110 says "RGB chromatic dispersion along the refracted bevel". Since the relief splits too, it must read: "RGB chromatic dispersion along the refracted bevel and the surface pattern (`0.0..=1.0`)." Change nothing else.

Check: `cargo test -p vitrum --lib look::`.
Expected size: one line.
