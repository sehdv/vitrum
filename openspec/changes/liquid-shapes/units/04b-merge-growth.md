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
- For each member M is its own opacity, raised towards that of a stronger member by how near that one is: M = the largest of lerp(own, other, w) over the group. w = smoothstep(f, f / 2, gap) with f = max(k, 2) and gap the distance between the two outlines (circular corners). So w = 1 up to a gap of f / 2 and 0 from f. r = own / M.
- Its distance in the group is d + (1 - r) (m + k + 2) with m = the smaller half side of the member. At r near 0 it reaches nobody; at r = 1 it is the true shape.
- Fold with the plain k: h = clamp(0.5 + 0.5 (d_a - d_b) / k, 0, 1); below k = 0.001 take the nearer one. Every value v = lerp(v_a, v_b, h), d additionally minus k h (1 - h).
- Group alpha = max(coverage(group distance) * blended opacity, each member's opacity * coverage of its distance in the group). The contact shadow is the strongest of: the group distance at the blended opacity, and each member's distance in the group at its own opacity.
- A member whose h is 0 contributes nothing: do not compute its normal.

## Tests that change (the file is not committed, so it may be rewritten)
- Fade: with full optics, at member opacity 0.02 every pixel is within 8/255 of the image without the member; over the sweep the outline of the group (alpha of a tint-only look) moves at most 2.5 px per step of 0.02 at k = 64 for members centred on or in the solid lens (a separate droplet that closes a neck may move faster); the solid lens never gets thinner.
- Small k: a member at opacity 0.003 leaves the solid lens unchanged within 1/255 for k = 0.0005, 0.001, 0.3 and 0.5.
- Far apart: any opacities, gap at least max(k + 12, k/2 + 28) + 2 px.
- Equal opacities below 1 (all 0.6): the group has its full size.

Check: `cargo test -p vitrum --lib glass_shader::`.
Expected size: fewer lines than now in fold_lens.

## Limits (settled after the attack)
- "A faint member leaves the solid lens alone" holds for a merge distance from 1 px and half sizes up to 140 px at opacity 0.02.
- The outline has no jumps. A jump keeps its size however small the opacity step is, a fast but steady movement does not. So wherever a step of 0.02 moves the outline by more than (m + k + 2) x 0.02 + 0.5 px, the same step cut into 8 parts moves it by at most half of that movement plus 0.5 px per part.
- Fifteen members at opacity 0.02 together change a pixel by at most 32/255 (measured: 21).
- A member farther from the stronger ones than the merge distance (at least 2 px) has its full size at every opacity.
