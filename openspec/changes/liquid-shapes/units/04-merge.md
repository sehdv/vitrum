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
3. Folding member b into the group a so far: k' = k * min(op_a, op_b); with k' < 0.001 take the nearer one; else h = clamp(0.5 + 0.5 (d_a - d_b) / k', 0, 1), every value v = lerp(v_a, v_b, h), and d additionally minus k' h (1 - h).
4. Group normal: blended normal divided by max(its length, 0.25).
5. Group opacity: the larger of the blended opacity and, over all members, opacity * smoothstep(0.75, -0.75, member distance).
6. The contact shadow uses the group's distance and opacity.

## Tests the lead insists on
- k = 0, or an empty mask, with overlapping and separate lenses: byte-identical to before.
- One member, or members farther apart than k: within 1/255 of the image without merging.
- Two lenses 8 px apart, k = 32: the midpoint is lens glass; at k = 0 it is not.
- Sweeping a member's opacity 0 to 1 over a solid lens of the same look: no pixel of the solid lens gets nearer to the bare pane than without the member; no jump above 24/255 between steps of 0.02.
- A lens outside the group that overlaps it: stays on top or below by its slot order.
- Swapping two members gives the same image within 1/255. 16 members: finite, opaque.

Check: `cargo test -p vitrum --lib glass_shader::`.
Expected size: about 90 changed lines plus tests.
