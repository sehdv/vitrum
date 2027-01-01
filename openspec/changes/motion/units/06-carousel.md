Goal: Swipe and flick the carousel
Owns: src/components/carousel.rs, tests/selfcheck_carousel_swipe.rs
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-motion
Read first: openspec/changes/motion/design.md and specs/motion/spec.md.
Reuse: finite_or in src/components/mod.rs, Spring1D, Easing.
Do not touch: committed selfcheck_ tests, other production files. In src/lib.rs and ci.yml other builders add their own lines at the same time: insert only yours.
Stop rule: report a wrong or unclear spec instead of guessing.

## Facts
GlassCarousel (src/components/carousel.rs) reacts to Down only: dots select, the outer quarters go to the next or previous page with wrapping. state() gives (active, offset in pages). VelocityTracker, rubber_band and Deceleration are in src/momentum.rs.

## Behaviour
- Down on a dot or in a side zone acts at once, as today, with the same return value.
- Any Down inside the bounds, except on a dot, also arms a drag. Movement of 6 px or more starts it. If a side zone had already changed the page, starting a drag first goes back to the page before the Down, so a swipe that begins at the edge does not move two pages.
- While dragging the offset follows the pointer: one bounds width is one page. Past the first and last page it is rubber-banded with one page as viewport; a drag never wraps.
- Up: the target is the page nearest to offset + projected momentum (rate Fast), at most one page away from the page where the drag began, within 0..page_count. The spring takes over at the shown offset with the drag's velocity. on_pointer returns Some(active) when the page changed, else None. Leave ends the drag in the same way.
- Move and Up without a Down inside do nothing.
- state().1 stays finite; a bounds width of 0 never starts a drag.

Check: `cargo test -p vitrum --test selfcheck_carousel_swipe` and `cargo test -p vitrum --lib components::carousel`.
Expected size: about 70 lines plus tests.
