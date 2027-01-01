Goal: a page that still slides never counts as the speed of the finger
Owns: src/components/carousel.rs, tests/selfcheck_caught_slide.rs
Worktree: C:\Users\vsehd\github\vitrum-wt\feat-motion
Read first: src/components/carousel.rs, units/06-carousel.md beside this file, tests/selfcheck_carousel_swipe.rs, tests/falsifier_pr23_r1_motion.rs (it fails now and must pass unchanged).
Do not touch: other production files, committed selfcheck_ files, tests/falsifier_* files.

## Facts
- Between a Down in the middle zone and the 6 px that start the drag the page keeps sliding, and step() records that slide in the velocity tracker. On a release within 80 ms it counts as finger velocity: a wrong page and a wrong launch speed of the spring. Example: 60 fps, width 400, the page slides from 0 to 1, a flick right of 50 px at 1500 px/s; page 1 becomes active although 0.37 is shown and the finger goes back.

## Behaviour
- Page and launch speed on release come from the shown offset and the movement of the pointer alone, whatever the pages did before or during the touch.
- Pages go on sliding under a finger that has not started a drag. Clicks, side zones, small wiggles and swipes of resting pages stay as they are.

## Tests
- All of tests/falsifier_pr23_r1_motion.rs and tests/selfcheck_carousel_swipe.rs pass unchanged.
- Your own: a catch during a slide towards either side, at the first and the last page, with a slide caught twice in a row; the launch speed never exceeds what the pointer moved.
Check: cargo test -p vitrum --test selfcheck_caught_slide --test falsifier_pr23_r1_motion --test selfcheck_carousel_swipe
Expected size: about 15 lines plus tests.
Stop rule: report a wrong or unclear spec instead of guessing.
