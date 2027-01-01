Goal: Deform a lens towards the point where it is pressed
Owns: src/press.rs, tests/selfcheck_press.rs
Callers: src/lib.rs (module and re-export of PressDeform), .github/workflows/ci.yml (a cargo test --lib press:: line in the core suite)
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-motion
Read first: openspec/changes/motion/design.md and specs/motion/spec.md.
Reuse: finite_or in src/components/mod.rs, Spring1D, Easing.
Do not touch: committed selfcheck_ tests, other production files. In src/lib.rs and ci.yml other builders add their own lines at the same time: insert only yours.
Stop rule: report a wrong or unclear spec instead of guessing.

## Interfaces (produces)
```rust
pub struct PressDeform  // Debug, Clone, Copy
impl PressDeform {
    pub fn new() -> Self;                                   // also Default
    /// `at` is the touched point relative to the element's centre, as a fraction of its half size (-1..1 per axis).
    pub fn press(&mut self, at: [f32; 2]);
    pub fn release(&mut self);
    pub fn step(&mut self, dt_secs: f32) -> bool;
    pub fn apply(&self, spec: LensSpec) -> LensSpec;
}
```
## Behaviour
- At rest apply returns the spec unchanged, bit for bit.
- Fully pressed, with s = 0.17 * min(width, height) bounded to 12 px: the lens moves by 0.5 * at * s, and grows by |at.x| * s in width and |at.y| * s in height around the moved centre. So the touched side goes out by s and the opposite side stays put. The corner radius grows by a quarter of the smaller growth, at most half the smaller side; the limit never lowers a radius that was already larger.
- Pressing moves by a spring (omega 28), releasing by a softer one (omega 18). Moving the touch point while pressed glides. After release it settles exactly at rest.
- at is clamped to -1..1; non-finite counts as 0. Every output is finite for a finite spec; size never shrinks.

Check: `cargo test -p vitrum --test selfcheck_press` and `cargo test -p vitrum --lib press::`.
Expected size: about 80 lines plus tests.
