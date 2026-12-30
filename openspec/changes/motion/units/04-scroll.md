Goal: Combine dragging, wheel, momentum and bounce for one axis
Owns: src/scroll.rs, tests/selfcheck_scroll.rs
Callers: src/lib.rs (module and re-export of Scroller), .github/workflows/ci.yml (a cargo test --lib scroll:: line in the core suite)
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-motion
Read first: openspec/changes/motion/design.md and specs/motion/spec.md.
Reuse: finite_or in src/components/mod.rs, Spring1D, Easing.
Do not touch: committed selfcheck_ tests, other production files. In src/lib.rs and ci.yml other builders add their own lines at the same time: insert only yours.
Stop rule: report a wrong or unclear spec instead of guessing.

## Interfaces
Consumes: VelocityTracker, Momentum, Deceleration, rubber_band (units/01), Spring1D.
Produces:
```rust
pub struct Scroller  // Debug, Clone
impl Scroller {
    pub fn new(content: f32, viewport: f32) -> Self;
    pub fn set_extent(&mut self, content: f32, viewport: f32);
    pub fn offset(&self) -> f32;          // shown offset, may overshoot while dragging or bouncing
    pub fn max_offset(&self) -> f32;      // max(content - viewport, 0)
    pub fn begin_drag(&mut self, pointer: f32);
    pub fn drag_to(&mut self, pointer: f32);
    pub fn end_drag(&mut self);
    pub fn wheel(&mut self, delta: f32);
    pub fn scroll_to(&mut self, offset: f32);   // glides by spring, bounded
    pub fn step(&mut self, dt_secs: f32) -> bool;
    pub fn is_dragging(&self) -> bool;
}
```
## Behaviour
- Dragging: the content follows the pointer (pointer up by 10 px = offset + 10) within the limits; the part past a limit is shown through rubber_band with the viewport as d. Dragging back retraces the same path.
- begin_drag stops any movement at the shown offset: catching bouncing content makes no jump.
- end_drag inside the limits starts momentum; past a limit it springs back to the limit (omega 14), carrying the velocity. Momentum that reaches a limit goes over into the same spring.
- wheel moves the target by delta, bounded to the limits, by spring (omega 24); wheel steps in quick succession add up. It is ignored while dragging.
- Content smaller than the viewport: max_offset 0; it can be pulled and returns.
- set_extent keeps the offset; when it is now past the limit and nobody drags, it springs back.
- It settles exactly, then step returns false. Non-finite input is ignored; negative sizes count as 0; offset is always finite.

Check: `cargo test -p vitrum --test selfcheck_scroll` and `cargo test -p vitrum --lib scroll::`.
Expected size: about 150 lines plus tests.
