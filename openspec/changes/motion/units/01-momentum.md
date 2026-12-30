Goal: Measure pointer velocity and continue it as momentum
Owns: src/momentum.rs, tests/selfcheck_momentum.rs
Callers: src/lib.rs (module and re-export of VelocityTracker, Momentum, Deceleration, rubber_band), .github/workflows/ci.yml (a cargo test --lib momentum:: line in the core suite)
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-motion
Read first: openspec/changes/motion/design.md and specs/motion/spec.md.
Reuse: finite_or in src/components/mod.rs, Spring1D, Easing.
Do not touch: committed selfcheck_ tests, other production files. In src/lib.rs and ci.yml other builders add their own lines at the same time: insert only yours.
Stop rule: report a wrong or unclear spec instead of guessing.

## Interfaces (produces)
```rust
pub struct VelocityTracker  // Debug, Clone, Default
impl VelocityTracker {
    pub fn reset(&mut self, position: f32);
    pub fn push(&mut self, dt_secs: f32, position: f32);
    pub fn velocity(&self) -> f32;                 // px per s, over the last 80 ms
}
pub enum Deceleration { Normal, Fast }             // 0.998 and 0.99 per ms; Default = Normal
pub struct Momentum  // Debug, Clone, Copy, PartialEq
impl Momentum {
    pub fn new(position: f32, velocity: f32, rate: Deceleration) -> Self;
    pub fn step(&mut self, dt_secs: f32) -> bool;  // true while moving
    pub fn position(&self) -> f32;
    pub fn velocity(&self) -> f32;
    pub fn rest_position(&self) -> f32;            // where it would come to rest
}
pub fn rubber_band(overshoot: f32, viewport: f32) -> f32;  // odd in overshoot
```
## Behaviour
- Velocity: (last - first) / time over the samples of the last 80 ms; 0 with fewer than two samples or when the pointer rested that long. Storage is a fixed-size array, no allocation; at more samples than fit, the oldest go first.
- Momentum by the closed forms in design.md. It stops when the speed falls to 5 px per s; rest_position is the closed-form position at that moment, so there is no jump. A launch below 5 px per s rests where it started. Splitting a time span into any steps gives the same position within 0.5 px.
- rubber_band(x, d) as in design.md; viewport <= 0 or non-finite gives 0.
- Non-finite positions or times are ignored; negative or zero dt does not move anything. Output is always finite. Velocity is bounded to +-20000 px per s.

Check: `cargo test -p vitrum --test selfcheck_momentum` and `cargo test -p vitrum --lib momentum::`.
Expected size: about 120 lines plus tests.
