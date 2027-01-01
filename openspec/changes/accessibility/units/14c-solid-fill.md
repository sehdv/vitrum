Goal: a solid pane is filled with exactly its solid colour
Owns: src/renderer.rs, src/tests/selfcheck_solid_fill.rs
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-accessibility
Do not touch: other production files, committed selfcheck_ files.
Stop rule: report a wrong or unclear spec instead of guessing.

## The fault
GlassRenderer::set_solid_backdrop(Some(rgb)) replaces only the picture behind the glass. The look's own tint (0.88 or more) is still laid over it, so in high contrast a dark preset under a light theme shows a dark pane instead of the window colour, and the light that follows the pointer adds white.

## Behaviour
- While a solid colour is set, the values handed to the shader use that colour as tint colour, and no pointer light. The renderer's own look and options are not changed, so everything comes back bit for bit when the solid colour is taken away.
- Transparency off gives as solid colour the look's own tint, so there the fill stays what it is today.
- The flat middle of the pane then equals the solid colour within 1 level, for every preset. The bevel band at the edge may stay a few levels darker; lenses keep their own tint.
- Without a solid colour every byte is as before.
- If a committed selfcheck_ test pins the old fill, stop and report the line.

Check: cargo test -p vitrum --lib renderer::
Expected size: about 10 lines plus tests.
