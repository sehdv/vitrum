Goal: Scroll content in two directions with bars
Owns: src/components/scroll_area.rs, tests/selfcheck_scroll_area.rs
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-components
Read first: openspec/changes/components/design.md and specs/components/spec.md.
Pattern to follow: src/components/select.rs and src/components/tab_strip.rs (struct, new, on_pointer, on_key, step, lens getters), Spring1D, UiRect.
Do not touch: committed selfcheck_ tests, other production files. In src/components/mod.rs (and src/lib.rs where the unit says so) add only your own lines; other builders do the same.
Stop rule: report a wrong or unclear spec instead of guessing.

Uses Scroller (src/scroll.rs): read its real API first. One Scroller per axis.

## Produces
- `GlassScrollArea::new(bounds: UiRect, content: [f32; 2])`, `set_content([f32; 2])`, `set_bounds(UiRect)`
- `offset() -> [f32; 2]`, `visible() -> UiRect` in content coordinates, `scroll_to([f32; 2])`, `reveal(UiRect)`: the smallest movement that shows a rectangle of the content.
- `on_pointer(PointerEvent) -> bool`, `on_wheel(delta: [f32; 2]) -> bool`, `on_key(KeyCode) -> bool`, `step(dt) -> bool`, `thumb(axis) -> Option<UiRect>`, `lenses() -> Vec<LensSpec>` (at most the two thumbs).

## Behaviour
- A bar exists only on an axis whose content is longer than the view. Bars lie 2 px inside the right and lower edge, 6 px wide, 10 px under the pointer, and fade out 1 s after the last movement; while the pointer is on them they stay.
- Thumb length = view / content of the track, at least 24 px. Dragging it moves the content so that the thumb stays under the pointer; a press on the track goes one page towards the pointer.
- Dragging the content itself scrolls with momentum and rubber band, as Scroller does.
- Keys: arrows 40 px, PageUp and PageDown one view minus 40 px, Home and End to the ends of the vertical axis.
- on_wheel and on_key return false when nothing can move that way, so the app can pass the event to an outer area.
- Content smaller than the view: offset 0, no bars, every event returns false.

Check: `cargo test -p vitrum --test selfcheck_scroll_area`
Expected size: about 230 lines plus tests.
