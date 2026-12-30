Goal: Let a faint member of a merging group join as a smaller droplet that grows with its opacity
Owns: src/hlsl_sources.rs, src/tests/selfcheck_merge.rs
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-liquid-shapes
Read first: openspec/changes/liquid-shapes/design.md and specs/liquid-shapes/spec.md.
Do not touch: committed selfcheck_ tests, other production files. Tests build public structs with constructors or ..Default, never with every field listed.
Stop rule: report a wrong or unclear spec instead of guessing.

## State
units/04 is built but not committed: LensValues, lens_values, fold_lens and draw_lens in src/hlsl_sources.rs, tests in src/tests/selfcheck_merge.rs. Three tests are red. Keep what holds: the split of the loop, one member and k = 0 byte-identical, outsiders in slot order, the 16-member tests.

## Cause
A member at opacity 0.02 takes part in the folding with its full size. Wherever it is nearer it replaces distance, normal, tint and shadow of a solid lens at once: jumps up to 146/255, wrong colour at small k, lost shadow.

## New rule, replaces behaviour 3 of units/04 (the weight reduction by opacity ratio goes away, and so does k')
- M = the largest opacity in the group. r = opacity / M for each member.
- Its distance in the group is d + (1 - r) (m + k) with m = the smaller half side of the member. At r near 0 it reaches nobody; at r = 1 it is the true shape.
- Fold with the plain k: h = clamp(0.5 + 0.5 (d_a - d_b) / k, 0, 1); below k = 0.001 take the nearer one. Every value v = lerp(v_a, v_b, h), d additionally minus k h (1 - h).
- Group alpha = max(coverage(group distance) * blended opacity, each member's opacity * coverage of its distance in the group). The contact shadow uses the group distance and the larger of the blended opacity and those member terms.
- A member whose h is 0 contributes nothing: do not compute its normal.

## Tests that change (the file is not committed, so it may be rewritten)
- Fade: with full optics, at member opacity 0.02 every pixel is within 8/255 of the image without the member; over the sweep the outline of the group (alpha of a tint-only look) moves at most 2.5 px per step of 0.02 at k = 64; the solid lens never gets thinner.
- Small k: a member at opacity 0.003 leaves the solid lens unchanged within 1/255 for k = 0.0005, 0.001, 0.3 and 0.5.
- Far apart: equal opacities only, gap at least max(k + 12, k/2 + 28) + 2 px.
- Equal opacities below 1 (all 0.6): the group has its full size.

Check: `cargo test -p vitrum --lib glass_shader::`.
Expected size: fewer lines than now in fold_lens.
