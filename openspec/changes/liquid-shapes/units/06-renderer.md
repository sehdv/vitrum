Goal: Keep liquid parameters in the renderer and spring the presence
Owns: src/renderer.rs, src/tests/selfcheck_liquid_state.rs
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-liquid-shapes
Read first: openspec/changes/liquid-shapes/design.md and specs/liquid-shapes/spec.md.
Do not touch: committed selfcheck_ tests, other production files. Tests build public structs with constructors or ..Default, never with every field listed.
Stop rule: report a wrong or unclear spec instead of guessing.

## Facts
set_look, set_lens, is_animating and the frame function are in src/renderer.rs; Spring1D in src/spring.rs. A renderer needs a real window, so the state goes into a small private struct in the same file that tests can drive without one.

## Interfaces (produces)
```rust
impl GlassRenderer { pub fn set_liquid(&mut self, liquid: LiquidParams) }
```
## Behaviour
- Parameters are sanitized on entry. Presence moves by Spring1D towards its new value and is clamped to 0..=1 when packed, so an overshoot never leaves the range; it settles exactly on the target. All other values apply at once.
- set_liquid snaps presence as long as this renderer has not drawn a frame (has_rendered_once is false), so a window attached with presence 0 never flashes. After the first frame every change springs, also the first one.
- Setting equal parameters does not mark the renderer dirty. While presence moves, is_animating is true; once settled it is false.
- The frame passes `to_gpu(lenses.packed_mask(merge_slots))` to `with_liquid`.

Check: `cargo test -p vitrum --lib renderer::`.
Expected size: about 50 lines plus tests.
