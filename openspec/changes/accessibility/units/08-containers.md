Goal: Describe buttons, navigation, overlays and cards to screen readers
Owns: src/access_containers.rs, tests/selfcheck_access_containers.rs
Files below src/ use .expect(..), never .unwrap(), tests too.
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-accessibility
Read first: openspec/changes/accessibility/design.md, the files under specs/, and src/access.rs.
Do not touch: committed selfcheck_ tests, other production files. In src/lib.rs, Cargo.toml and ci.yml add only the lines your unit needs.
Stop rule: report a wrong or unclear spec instead of guessing.
Files below src/ use .expect(..), never .unwrap(), tests too (node scripts/lint-quality.mjs).

## Consumes
`trait Accessible` with `access_node` and `access_item` in src/access.rs (units 06 and 07); src/access_values.rs and src/access_choices.rs are the model for style and helpers.

## Produces
In src/access_containers.rs the implementation for every control in src/components/ that reacts to a pointer or shows a state and has none yet: button, fab, search pill, accordion, sidebar, navbar, breadcrumb, command bar, floating toolbar, dock, carousel, tree row, modal, drawer, popover, context bar, radial menu, tooltip, toast, notification stack, action sheet, bottom sheet, alert banner, spotlight, media card, mini player, title bar. A control that only draws (shimmer, metric tile and the like) gets none; list those you left out.
- Open overlays are Dialog, AlertDialog, Menu or the like and carry the modal flag only when they trap the focus; a closed one is hidden. Toasts and banners are live regions (status polite, alert assertive).
- Accordion and tree row carry the expanded state.
- What Windows makes of a node decides, not only the ARIA pattern: accesskit_consumer (node.rs:674-689) treats a node with `selected` or `expanded` as not invocable. So a Button never carries `selected` (use aria_current for the current entry of a navigation), and an expandable node offers Expand when closed and Collapse when open next to Click. Reuse the test windows_can_press_whatever_offers_a_click of unit 07 as the model: every action offered must be usable through a Windows pattern.

## Rules for every node
- The role that the ARIA Authoring Practices give the control; a control without its own pattern takes the nearest one. Name the source in the test table.
- The label is the argument. State and value come from the control's own getters, never from a copy. Where the visible text belongs to the app (the name of a tab), the node carries position in set and size of set, and the app may call set_value on the node.
- Actions: only what the control can really do (Click, Focus, Increment, Decrement, SetValue).
- A disabled or hidden part says so if the control knows it.
- Never a panic and never a non-finite number, whatever state the control is in.
- If a control has no public getter for a state that its node needs, stop and list all of them at once; do not add getters yourself.


## Tests the lead insists on
- One table with every control: role, label, state open and closed, actions, number of parts; then change each with on_key or its own methods and check that the node follows.
- access_item with hostile indexes gives None.
- Every node goes through AccessTree::set and an accesskit_consumer tree without a panic.

Check: `cargo test -p vitrum --test selfcheck_access_containers`
Expected size: about 260 lines plus tests
