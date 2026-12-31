Goal: Describe controls with a choice to screen readers
Owns: src/access_choices.rs, tests/selfcheck_access_choices.rs
Callers: src/access.rs (only the trait method below)
Files below src/ use .expect(..), never .unwrap(), tests too.
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-accessibility
Read first: openspec/changes/accessibility/design.md, the files under specs/, and src/access.rs.
Do not touch: committed selfcheck_ tests, other production files. In src/lib.rs, Cargo.toml and ci.yml add only the lines your unit needs.
Stop rule: report a wrong or unclear spec instead of guessing.
Files below src/ use .expect(..), never .unwrap(), tests too (node scripts/lint-quality.mjs).

## Consumes
`trait Accessible` in src/access.rs; src/access_values.rs is the model for style and helpers (make a helper pub(crate) there instead of writing it twice; that is a Callers change).

## Produces
- In the trait, with an empty default: `fn access_item(&self, index: usize, label: &str) -> Option<accesskit::Node>`: one part of a group (a radio, a tab, an option), None when there is no such part. The app gives each part an id of its own.
- In src/access_choices.rs the implementation for GlassCheckbox, GlassSwitch, GlassRadioGroup, GlassSegmentedTabs, GlassTabStrip, GlassSheetTabs, GlassChipGroup, GlassSelect, GlassColorSwatch, GlassPagination, GlassTagInput, GlassCalendarPill. A group gives the node of the group, and its parts through access_item with selected or toggled state, position in set and size of set.

## Rules for every node
- The role that the ARIA Authoring Practices give the control; a control without its own pattern takes the nearest one. Name the source in the test table.
- The label is the argument. State and value come from the control's own getters, never from a copy. Where the visible text belongs to the app (the name of a tab), the node carries position in set and size of set, and the app may call set_value on the node.
- Actions: only what the control can really do (Click, Focus, Increment, Decrement, SetValue).
- A disabled or hidden part says so if the control knows it.
- Never a panic and never a non-finite number, whatever state the control is in.
- If a control has no public getter for a state that its node needs, stop and list all of them at once; do not add getters yourself.


## Tests the lead insists on
- One table with every control: role, label, state, actions, number of parts; then change each with on_key and check that the group and exactly the right part follow.
- access_item with an index past the end, usize::MAX and an empty group gives None.
- Every node goes through AccessTree::set and an accesskit_consumer tree without a panic.

Check: `cargo test -p vitrum --test selfcheck_access_choices`
Expected size: about 170 lines plus tests
