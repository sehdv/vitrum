Goal: Edit text over several lines
Owns: src/components/text_area.rs, tests/selfcheck_text_area.rs
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-components
Read first: openspec/changes/components/design.md and specs/components/spec.md.
Pattern to follow: src/components/select.rs and src/components/tab_strip.rs (struct, new, on_pointer, on_key, step, lens getters), Spring1D, UiRect.
Do not touch: committed selfcheck_ tests, other production files. In src/components/mod.rs (and src/lib.rs where the unit says so) add only your own lines; other builders do the same.
Stop rule: report a wrong or unclear spec instead of guessing.

Uses TextEdit (unit 01) and Scroller (src/scroll.rs): read their real APIs first.

## Produces
- `pub trait TextLayout { fn caret(&self, offset: usize) -> UiRect; fn offset_at(&self, point: [f32; 2]) -> usize; fn height(&self) -> f32; }` in content coordinates. The app implements it with its font; vitrum has none.
- `GlassTextArea::new(bounds: UiRect, max_chars: usize)`, `edit()`, `edit_mut()`, `on_key(Modifiers, KeyCode, &dyn TextLayout) -> TextEvent`, `on_pointer(PointerEvent, extend: bool, &dyn TextLayout) -> TextEvent`, `text_changed(&dyn TextLayout)`: to be called after every edit once the app has laid out the text, `offset() -> f32`, `set_focused`, `caret_visible()`, `step(dt)`, `lenses()`.

## Behaviour
- Up and Down go to the line above or below and keep the x position of the first of several such moves; on the first and last line they go to the start and end. PageUp and PageDown go one view. With Shift all of them extend. Home and End go to the ends of the visible line, wrapped lines included. Everything else goes to TextEdit.
- Press sets the caret, moving while pressed selects, a second press within 0.5 s at the same place selects the word, a third the line.
- After a key or edit the caret line is scrolled into view, with the smallest movement.
- A layout that answers nonsense (offset too large or inside a character, NaN, no height) must not panic or put the caret between the bytes of a character.
- The caret blinks as in GlassPillInput and shows at once after every edit or move.

Check: `cargo test -p vitrum --test selfcheck_text_area`, with a fixed-width test layout that wraps.
Expected size: about 230 lines plus tests.
