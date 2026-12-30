Goal: Let a spring far from zero come to rest
Owns: src/spring.rs, tests/selfcheck_spring_rest.rs
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-motion
Read first: openspec/changes/motion/design.md and specs/motion/spec.md.
Reuse: finite_or in src/components/mod.rs, Spring1D, Easing.
Do not touch: committed selfcheck_ tests, other production files. In src/lib.rs and ci.yml other builders add their own lines at the same time: insert only yours.
Stop rule: report a wrong or unclear spec instead of guessing.

## The fault
Spring1D::step (src/spring.rs:50) adds the remaining movement to the value. Near 5000 one f32 step is 0.0005, so the last small movements round away: the value stops while the velocity stays above the rest limit of 0.01 (:78). step returns true for ever. Seen: value 4999.999, target 5000, velocity 0.011. A lens beyond x 4096 on a wide screen keeps the drawing thread awake.

## Behaviour
- step also comes to rest (value = target, velocity 0, returns false) when all of this holds: the step left the value unchanged, the distance to the target is at most 256 * f32::EPSILON * |target|, and the velocity is below 1.
- Every other step gives exactly the same bits as today. In particular a spring between 0 and 1 stepped with a tiny dt does not jump to its target, and a spring at its target with a velocity of 100 keeps moving.
- is_settled keeps its meaning. SpringRect gets the fix through Spring1D.

## Tests the lead insists on
- Targets 100 to 16000 and their negatives, omega 8 to 40, dt 1/30 to 1/1000: at rest within 5 s of step time. It must fail before the fix; name the failing cases.
- The same bits as the old formula, written out in the test, for values within +-100 over random targets and dt until rest.

Check: `cargo test -p vitrum --test selfcheck_spring_rest` and `cargo test -p vitrum --lib spring::`.
Expected size: about 6 lines plus tests.
