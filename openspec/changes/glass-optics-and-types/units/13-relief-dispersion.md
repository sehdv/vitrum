Goal: Split colours on the relief as on the rim
Owns: src/hlsl_sources.rs, src/tests/selfcheck_relief_dispersion.rs
Callers: src/glass_shader.rs (the #[path] test module line)
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-glass-optics
Do not touch: committed selfcheck_ tests, other production files, src/look.rs.
Stop rule: when a committed selfcheck_ test fails with this behaviour, stop with STATUS: BLOCKED, name the test and give the numbers. Do not bend the formula around the test. Also report a wrong or unclear spec.

Seen in real-window screenshots of every preset.

## Facts
The relief shift is the same for all channels, so Prismatic shows no rainbow and looks like Fluted. The rim scales red by (1 - disp) and blue by (1 + disp).

## Behaviour
- The relief shift is scaled by 1 - 0.25 dispersion for red and 1 + 0.25 dispersion for blue, everywhere in the pane; the rim shift keeps its own factors. The cap of 24 px holds per channel after both are added. The early return for a single sample applies only when the relief is zero or the dispersion is 0.
- Look dispersion 0: byte-identical to before.
- Prismatic preset over a white and black edge: at least one pixel whose red and blue differ by 40/255 or more; grey backdrops without edges stay grey within 1/255.

Check: `cargo test -p vitrum --lib glass_shader::`.
Expected size: about 6 lines plus tests.
