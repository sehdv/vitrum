Goal: the graphics card tells whether a region of a texture still has the pixels it had at the last copy
Owns: src/same_pixels.rs, src/tests/selfcheck_same_pixels.rs
Callers: src/lib.rs (only the mod line), .github/workflows/ci.yml (only a test line for the module if the workflow lists modules)
Worktree: C:/Users/vsehd/github/vitrum-wt/fix-idle-drawing
Read first: openspec/changes/fix-idle-drawing/design.md, src/blur.rs and src/shader.rs (how this crate compiles shaders and draws a full-screen triangle), src/d3d.rs.
Do not touch: other production files, committed selfcheck_ files.

## Behaviour (pub(crate) struct SamePixels)
- new(device).
- keep(context, texture, region): copies the region into an own texture (made anew when size or format differ). Later comparisons are against this copy.
- same(context, texture, region) -> bool: true only when a copy of the same size and format exists and every pixel of the region is bit-equal to it. The comparison is a draw that discards equal pixels inside an occlusion predicate or occlusion query, into the smallest target that works; explain in your spec how one sample per pixel is guaranteed (target of the region's size without colour writes, or another way).
- Waits for the answer at most 4 ms. No answer, a lost device or any error gives false.
- A one-bit difference in one channel of one pixel must be found: compare integer-exact (Load, not a filtered sample; say how equality of 8-bit unorm and other formats is decided).
- Leaves nothing bound that later draws of the blur or glass pass rely on; look at what they set themselves.
- A region outside the texture is clipped the same way in both calls; an empty one is not the same.

## Tests the lead insists on (WARP, no window, no capture)
- Equal; one bit in one channel at each corner, each edge and random places; another region size; another format; nothing kept yet.
- A change outside the region leaves it the same.
- keep after a change makes it the same again.
- After same(), a blur and a glass draw as in the existing shader tests give the same picture as without it.
- How long one comparison takes at 1920x1200 on the hardware device, as a number in the report, not as a test limit.

Check: cargo test -p vitrum --lib same_pixels::
Expected size: about 140 lines plus tests.
Stop rule: report a wrong or unclear spec instead of guessing.
