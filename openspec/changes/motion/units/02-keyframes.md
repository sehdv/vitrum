Goal: Add keyframe tracks and stagger delays
Owns: src/keyframes.rs, tests/selfcheck_keyframes.rs
Callers: src/lib.rs (module and re-export of Keyframe, Keyframes, StaggerFrom, stagger_delay), .github/workflows/ci.yml (a cargo test --lib keyframes:: line in the core suite)
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-motion
Read first: openspec/changes/motion/design.md and specs/motion/spec.md.
Reuse: finite_or in src/components/mod.rs, Spring1D, Easing.
Do not touch: committed selfcheck_ tests, other production files. In src/lib.rs and ci.yml other builders add their own lines at the same time: insert only yours.
Stop rule: report a wrong or unclear spec instead of guessing.

## Interfaces (produces)
```rust
pub struct Keyframe { pub at_secs: f32, pub value: f32, pub easing: Easing } // easing leads into this keyframe
pub struct Keyframes  // Debug, Clone, PartialEq
impl Keyframes {
    pub fn new(frames: &[Keyframe]) -> Self;
    pub fn looping(self, repeat: bool) -> Self;
    pub fn step(&mut self, dt_secs: f32) -> bool;    // true while running
    pub fn value(&self) -> f32;
    pub fn duration_secs(&self) -> f32;
    pub fn is_done(&self) -> bool;
    pub fn restart(&mut self);
}
pub enum StaggerFrom { First, Last, Center }
pub fn stagger_delay(index: usize, count: usize, step_secs: f32, from: StaggerFrom) -> f32;
```
## Behaviour
- Frames are sorted by time, stable; frames with a non-finite time or value are dropped; negative times become 0. Of several frames at one time the last one holds from that time on. No frames: value 0, done.
- Before the first frame its value holds, after the last one its value holds. On a frame's time the value is exactly that frame's.
- Looping wraps the time and never reports done, except when the duration is 0. A very large dt does not lose the phase by more than float rounding and never loops for long.
- stagger_delay: First index * step; Last (count - 1 - index) * step; Center distance from the middle * step, so the middle element (or both middle ones) starts first with 0. index >= count counts as the last index; count 0, or a step that is negative or non-finite, gives 0.

Check: `cargo test -p vitrum --test selfcheck_keyframes` and `cargo test -p vitrum --lib keyframes::`.
Expected size: about 110 lines plus tests.
