Goal: Show a row of menu titles that open menus
Owns: src/components/menubar.rs, tests/selfcheck_menubar.rs
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-components
Read first: openspec/changes/components/design.md and specs/components/spec.md.
Pattern to follow: src/components/select.rs and src/components/tab_strip.rs (struct, new, on_pointer, on_key, step, lens getters), Spring1D, UiRect.
Do not touch: committed selfcheck_ tests, other production files. In src/components/mod.rs (and src/lib.rs where the unit says so) add only your own lines; other builders do the same.
Stop rule: report a wrong or unclear spec instead of guessing.

Needs GlassMenu from src/components/menu.rs (unit 04): read its real API first.

## Produces
- `GlassMenuBar::new(bounds: UiRect, menus: Vec<(String, f32, Vec<MenuItem>)>)`: title, title width in px (the app measures text), items.
- `on_pointer(PointerEvent, within: UiRect) -> MenuEvent`, `on_key(KeyCode, within: UiRect) -> MenuEvent`, `activate(within)` for F10 or Alt, `open_index() -> Option<usize>`, `highlighted() -> Option<usize>`, `title_bounds(i) -> UiRect`, `panels()`, `step(dt)`, `lenses()`.

## Behaviour
- Pressing a title opens its menu below it; pressing it again closes it. With a menu open, moving over another title opens that one.
- Keys without an open menu: Left and Right move and wrap, Down, Up, Enter and Space open with the first item highlighted (Up: the last), Escape leaves the bar, a character goes to the next title starting with it.
- Keys with an open menu go to the menu first. Left on its first level, and Right on an item without a submenu, open the neighbouring menu with its first item highlighted.
- One menu open at most. Activating closes everything and leaves the bar.
- Titles that do not fit into bounds are cut off at its edge, never outside.

Check: `cargo test -p vitrum --test selfcheck_menubar`
Expected size: about 170 lines plus tests.
