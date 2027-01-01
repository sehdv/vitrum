Goal: Open a menu with submenus
Owns: src/components/menu.rs, tests/selfcheck_menu.rs
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-components
Read first: openspec/changes/components/design.md and specs/components/spec.md.
Pattern to follow: src/components/select.rs and src/components/tab_strip.rs (struct, new, on_pointer, on_key, step, lens getters), Spring1D, UiRect.
Do not touch: committed selfcheck_ tests, other production files. In src/components/mod.rs (and src/lib.rs where the unit says so) add only your own lines; other builders do the same.
Stop rule: report a wrong or unclear spec instead of guessing.

## Produces
- `enum MenuItem { Action { id: u32, label: String, enabled: bool }, Check { id: u32, label: String, on: bool, enabled: bool }, Separator, Submenu { label: String, items: Vec<MenuItem>, enabled: bool } }`
- `GlassMenu::new(items: Vec<MenuItem>, item_height: f32, width: f32)`
- `open_at(&mut self, at: [f32; 2], within: UiRect)`, `close()`, `is_open()`
- `on_pointer(PointerEvent) -> MenuEvent`, `on_key(KeyCode) -> MenuEvent` with Nothing, Activated(u32), Closed.
- `panels() -> Vec<MenuPanel>` for drawing: bounds, the items of that level, the highlighted index, and the rectangle of an item.
- `step(dt) -> bool`, `lenses() -> Vec<LensSpec>`: one per open panel plus one for the highlight.

## Behaviour
- Keys (WAI-ARIA menu pattern): Up and Down move and wrap, skipping separators and disabled items; Home and End; Right opens a submenu with its first item highlighted; Left and Escape close one level, Escape on the first level closes the menu; Enter and Space activate or open; a character goes to the next item starting with it.
- Pointer: moving over an item highlights it; a submenu opens after 0.2 s of rest on it, counted in step; moving diagonally towards an open submenu does not close it (the triangle from the pointer to the near corners of the panel keeps it open for at most 0.3 s). Up on an item activates it. A press outside every panel closes the menu.
- Activating a Check flips it. Activating closes all levels.
- A separator is a third of item_height high.
- Panels stay inside `within`: a menu that does not fit to the right opens to the left, one that does not fit below moves up. A panel higher than `within` starts at its top; say so in the docs.
- At most 4 levels. Deeper items are shown as disabled.
- An empty menu, or one with nothing enabled, opens, highlights nothing and does not hang on Up or Down.

Check: `cargo test -p vitrum --test selfcheck_menu`
Expected size: about 330 lines plus tests.
