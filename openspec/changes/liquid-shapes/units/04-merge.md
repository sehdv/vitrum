Goal: Join neighbouring lenses of a group into one liquid shape
Owns: src/hlsl_sources.rs, src/tests/selfcheck_merge.rs
Callers: src/glass_shader.rs (the #[path] test module line)
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-liquid-shapes
Read first: openspec/changes/liquid-shapes/design.md and specs/liquid-shapes/spec.md.
Do not touch: committed selfcheck_ tests, other production files. Tests build public structs with constructors or ..Default, never with every field listed.
Stop rule: report a wrong or unclear spec instead of guessing.

## Facts
The lens loop is in `ps_glass`. liquid.x = merge distance k in px, liquid.y = mask of packed lens indices, liquid.z = lens corner power (units/03).

## Behaviour
1. Split the loop body: values of one lens (distance, unit normal, dome coordinate nd, bevel, opacity, refraction boost, rim boost, tint) are gathered first, then one shared function draws a lens from them. A group is drawn by the same function from blended values. No copy of the optics.
2. Group: the lenses whose mask bit is set and whose opacity is above 0.002, only when k > 0. It is drawn once, at the place of its first member in the loop; the other members are skipped there. Lenses outside the group are drawn as today, in order.
3. Folding member b into the group a so far: k' = k * min(op_a, op_b); with k' < 0.001 take the nearer one; else h = clamp(0.5 + 0.5 (d_a - d_b) / k', 0, 1), then the weight of the fainter side is reduced where the stronger one covers: with r = min(op) / max(op) and c = coverage of the stronger side at this pixel, multiply the fainter side's weight (h or 1 - h) by lerp(1, r, c) and give the rest to the stronger side. Every value v = lerp(v_a, v_b, h), and d additionally minus k' h (1 - h). This keeps the rim of a solid lens visible while another fades in over it.
4. Group normal: blended normal divided by max(its length, 0.25).
5. Coverage of a distance is smoothstep(0.75, -0.75, distance). Group alpha = max(coverage(group distance) * blended opacity, each member's opacity * its own coverage), so one member is exact. The shadow uses the larger of the blended opacity and those member terms.
6. The contact shadow uses the group's distance and opacity.

## Tests the lead insists on
- k = 0, or an empty mask, with overlapping and separate lenses: byte-identical to before.
- One member: byte-identical. Members at least max(k, k/2 + 28) + 2 px apart: within 1/255 of the image without merging. (Nearer ones share one contact shadow instead of two that multiply; that is wanted.)
- Two lenses 8 px apart, k = 32: the midpoint is lens glass; at k = 0 it is not.
- Sweeping a member's opacity 0 to 1 over a solid lens of the same look: no pixel of the solid lens gets nearer to the bare pane than without the member; no jump above 24/255 between steps of 0.02.
- A lens outside the group that overlaps it: stays on top or below by its slot order.
- Swapping two members gives the same image within 1/255; with more, only where at most two interact. 16 members: opaque, no black.

Check: `cargo test -p vitrum --lib glass_shader::`.
Expected size: about 90 changed lines plus tests.
