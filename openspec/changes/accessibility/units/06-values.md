Goal: Describe controls that hold a value to screen readers
Owns: src/access_values.rs, tests/selfcheck_access_values.rs
Callers: src/access.rs (only the trait below)
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-accessibility
Read first: openspec/changes/accessibility/design.md, the files under specs/, and src/access.rs.
Do not touch: committed selfcheck_ tests, other production files. In src/lib.rs, Cargo.toml and ci.yml add only the lines your unit needs.
Stop rule: report a wrong or unclear spec instead of guessing.
Files below src/ use .expect(..), never .unwrap(), tests too (node scripts/lint-quality.mjs).

## Produces
In src/access.rs, exported from the crate: `pub trait Accessible { fn access_node(&self, label: &str) -> accesskit::Node; }` with a doc example. Units 07 and 08 implement it for the other controls.
In src/access_values.rs: the implementation for GlassSlider, GlassRangeSlider, GlassDial, GlassStepper, GlassRating, GlassVolumeHud, GlassCompareSlider, GlassContrastSlider, GlassSplitPane, GlassProgress, GlassGauge, GlassTimeline.
- A range slider has two handles but one id: the node gives the handle that keys move now as value, and the other bound as minimum or maximum of it.

## Rules for every node
- The role that the ARIA Authoring Practices give the control; a control without its own pattern takes the nearest one. Name the source in the test table.
- The label is the argument. State and value come from the control's own getters, never from a copy. Where the visible text belongs to the app (the name of a tab), the node carries position in set and size of set, and the app may call set_value on the node.
- Actions: only what the control can really do (Click, Focus, Increment, Decrement, SetValue).
- A disabled or hidden part says so if the control knows it.
- Never a panic and never a non-finite number, whatever state the control is in.
- If a control has no public getter for a state that its node needs, stop and list all of them at once; do not add getters yourself.

## Tests the lead insists on
- One table with every control of the unit: role, label, value, range, state, actions; then change each control with on_key and check that the node follows.
- Every node goes through AccessTree::set and an accesskit_consumer tree without a panic.

Check: `cargo test -p vitrum --test selfcheck_access_values`
Expected size: about 150 lines plus tests
