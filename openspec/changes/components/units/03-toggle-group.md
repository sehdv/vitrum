Goal: Switch several options of one group on and off
Owns: src/components/toggle_group.rs, tests/selfcheck_toggle_group.rs
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-components
Read first: openspec/changes/components/design.md and specs/components/spec.md.
Pattern to follow: src/components/select.rs and src/components/tab_strip.rs (struct, new, on_pointer, on_key, step, lens getters), Spring1D, UiRect.
Do not touch: committed selfcheck_ tests, other production files. In src/components/mod.rs (and src/lib.rs where the unit says so) add only your own lines; other builders do the same.
Stop rule: report a wrong or unclear spec instead of guessing.

A row of joined buttons such as bold, italic, underline. GlassSegmentedTabs (src/components/tabs.rs) picks exactly one; this one allows any number.

## Produces
- `GlassToggleGroup::new(bounds: UiRect, count: usize)`, count at least 1, at most 16 (MAX_LENSES).
- `is_on(i) -> bool`, `set_on(i, bool)`, `focused() -> usize`
- `on_pointer(PointerEvent) -> Option<usize>` and `on_key(KeyCode) -> Option<usize>`: the option whose state changed.
- `step(dt) -> bool`, `lenses() -> Vec<LensSpec>`: one lens per run of neighbouring options that are on, so neighbours look like one piece.

## Behaviour
- A click (down and up on the same option) toggles it. Up elsewhere, or Leave, does nothing.
- Left and Right move the focus and stop at the ends, Home and End go to the ends, Space and Enter toggle the focused one. Moving returns None.
- A lens appears and disappears through its opacity; when two runs join or split, no lens jumps: edges move on springs. If that needs more than one lens per option, report it.

Check: `cargo test -p vitrum --test selfcheck_toggle_group`
Expected size: about 130 lines plus tests.
