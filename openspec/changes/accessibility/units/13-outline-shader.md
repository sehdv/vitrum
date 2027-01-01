Goal: the glass shader can draw a solid outline along the edge of the pane
Owns: src/hlsl_sources.rs, src/tests/selfcheck_outline.rs
Callers: src/glass_shader.rs (the constant buffer for it, its place in the draw call and the #[path] mod line)
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-accessibility
Read first: openspec/changes/accessibility/design.md, ps_glass in src/hlsl_sources.rs, src/glass_shader.rs (GlassConstants is locked at 960 bytes by a test).
Do not touch: other production files, committed selfcheck_ files. The line that starts with "float fold = smoothstep(0.8, 1.8," stays character for character.

## Behaviour
- A second constant buffer at register b2 (b1 is taken by another branch) with one float4: xyz = colour, w = width in px; w = 0 means none. Its own small struct in glass_shader.rs.
- With width 0 every pixel is byte for byte as before; the buffer is always bound, so no value of an earlier draw is left in it.
- With a width, the pixels from the pane's edge inwards over that width have the colour, opaque, over tint, rim, lenses at the edge and cursor light; the outer side is antialiased like the pane's own edge. It follows the shape (corner radii per corner, squircle, capsule), so its width is the same all the way round, within 1 px.
- presence fades it like the rest of the glass. It moves or sizes nothing.
- Hostile values (NaN, negative, wider than the pane) draw no NaN; a width beyond half the pane fills it.

## Tests (WARP readback as the existing shader tests)
- Byte equality with width 0 over all presets and shapes; the same after a draw with an outline.
- Colour, width along straight edges and corners at 1, 2 and 3 px and at scale 150 % (3 px), inside untouched.
- Contrast: white outline on black and black on white has at least 7:1 against the solid fill.

Check: cargo test -p vitrum --lib glass_shader::
Expected size: about 40 lines plus tests.
Stop rule: report a wrong or unclear spec instead of guessing.
