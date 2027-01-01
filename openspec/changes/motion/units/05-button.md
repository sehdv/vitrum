Goal: Let a pressed button lean towards the touched point
Owns: src/components/button.rs, tests/selfcheck_button_press.rs
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-motion
Read first: openspec/changes/motion/design.md and specs/motion/spec.md.
Reuse: finite_or in src/components/mod.rs, Spring1D, Easing.
Do not touch: committed selfcheck_ tests, other production files. In src/lib.rs and ci.yml other builders add their own lines at the same time: insert only yours.
Stop rule: report a wrong or unclear spec instead of guessing.

## Facts
GlassButton (src/components/button.rs) scales to 0.95 while pressed and springs back; that stays. PressDeform is in src/press.rs (units/03).

## Behaviour
- Down inside presses PressDeform at the touched point, relative to the centre of the bounds; Move while pressed updates it (also outside, clamped); Up and Leave release it.
- lens_spec applies it last. step returns true while it moves.
- Hit testing, click results and states are unchanged. An untouched or hovered button gives exactly the lens it gave before.
- A press at the centre gives the lens it gave before, within 0.01 px.

Check: `cargo test -p vitrum --test selfcheck_button_press` and `cargo test -p vitrum --lib components::button`.
Expected size: about 20 lines plus tests.
