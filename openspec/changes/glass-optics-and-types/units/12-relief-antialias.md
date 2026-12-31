Goal: Average four sub-pixel shifts so relief does not break thin lines into dashes
Owns: src/hlsl_sources.rs, src/tests/selfcheck_relief_antialias.rs
Callers: src/glass_shader.rs (the #[path] test module line)
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-glass-optics
Do not touch: committed selfcheck_ tests, other production files, src/look.rs.
Stop rule: when a committed selfcheck_ test fails with this behaviour, stop with STATUS: BLOCKED, name the test and give the numbers. Do not bend the formula around the test. Also report a wrong or unclear spec.

Seen in real-window screenshots of every preset.

## Facts
Each pixel takes one bent sample, so 1 px lines under Reeded, Prismatic and Diamond turn into dashes and stairs.

## Behaviour
- With relief active, the pane colour is the mean of four samples. Each uses the relief shift found at p plus one of the offsets (0.125, 0.375), (-0.375, 0.125), (0.375, -0.125), (-0.125, -0.375) px. The base position is not offset: where the slope is constant all four agree and the image stays as sharp as before.
- The 24 px cap applies to each sample. The relief highlight is the mean over the same four slopes.
- Without relief nothing changes, byte for byte, and no extra sample is taken. Lenses are unchanged.
- To pay for it, the four samples may read the sharp capture through the linear sampler instead of the cubic filter, but only if flat parts of a relief pane (Seeded between bubbles) stay within 2/255 of the smooth pane at frost 0 and refraction 0.
- Test: a 1 px black diagonal line on white under Prismatic and Reeded. The number of pixel rows in which the line vanishes (no pixel darker than 90 percent white) falls to at most half of the single-sample value; take that value before the change.

Check: `cargo test -p vitrum --lib glass_shader::`.
Expected size: about 30 lines plus tests.
