Goal: Collect the accessibility nodes of a window
Owns: src/access.rs, tests/selfcheck_access_tree.rs
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-accessibility
Read first: openspec/changes/accessibility/design.md and the matching file under specs/.
Do not touch: committed selfcheck_ tests, other production files. In src/lib.rs, Cargo.toml and ci.yml add only the lines your unit needs.
Stop rule: report a wrong or unclear spec instead of guessing.

## Facts
- accesskit 0.25.2. Read its real API in the cargo registry source before writing (Node, Role, TreeUpdate, Tree, TreeId, NodeId, Rect).
- FocusId is u32 (src/focus.rs:9). UiRect is in src/components/mod.rs:145, in window pixels.
- CI runs lib tests by module name: inline tests in a new module need a line in .github/workflows/ci.yml. Integration tests run without one, so put your tests in the test file.

## Produces
- `pub use accesskit;` in src/lib.rs, module `access`, type `AccessTree` re-exported at the root.
- `AccessTree::new(title: &str) -> Self`
- `set(&mut self, id: FocusId, bounds: UiRect, node: accesskit::Node)`: adds or replaces. A new id goes to the end of the order.
- `remove(&mut self, id: FocusId)`; an unknown id does nothing.
- `update(&self, focused: Option<FocusId>) -> accesskit::TreeUpdate`: root (window role, title) with all nodes as children in order of adding.
- `focus_id(node: accesskit::NodeId) -> Option<FocusId>`: back from a node to the app's id; None for the root and foreign ids.

## Behaviour
- Every FocusId from 0 to u32::MAX has its own node id, none equal to the root's.
- Focus on an id that is not in the tree, or None, puts the focus on the root. AccessKit rejects a focus that is not in the tree.
- Bounds: x, y, x + width, y + height. Not finite or negative sizes give an empty rectangle at a finite place, never NaN.
- Replacing a node keeps its place in the order. Removing and setting again puts it at the end.

## Tests the lead insists on
- Feed the updates to accesskit_consumer's tree if it can be a dev-dependency at the version accesskit_windows 0.35.3 uses; it panics on invalid trees, which is the outside check. Random sequences of set, remove, focus.

Check: `cargo test -p vitrum --test selfcheck_access_tree`
Expected size: about 80 lines plus tests.
