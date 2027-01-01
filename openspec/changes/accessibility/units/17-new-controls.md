Goal: the nine controls added last describe themselves to screen readers like all others
Owns: src/access_compound.rs, tests/selfcheck_access_compound.rs
Callers: src/lib.rs (one mod line)
Worktree: C:\Users\vsehd\github\vitrum-wt\feat-accessibility
Read first: openspec/changes/accessibility/specs/screen-reader-tree, units 06 to 08c beside this file (the rules the other controls follow), src/access.rs, src/access_choices.rs, src/access_values.rs, tests/selfcheck_access_choices.rs, and the nine controls in src/components: code_input, combobox, menu, menubar, scroll_area, spinner, table, text_area, toggle_group.
Do not touch: other production files, committed selfcheck_ files, tests/falsifier_* files.

## Behaviour
- Each of the nine implements Accessible. Role, states, values, actions, access_item, position and size of set follow the ARIA Authoring Practices pattern of the control and the choices made for its nearest neighbour in the other access_ files.
- Only what the control really knows and really does is stated: no action it cannot carry out, no value it does not hold. State that is open, selected, checked, disabled or sorted is stated where the control has it.
- Text that a user typed into a masked field is never in a node.
- A wrong index gives None. Hostile sizes never panic; a table or text of 100,000 entries costs no walk over all of them for one node.

## Tests
- A table per control: state in, role and properties out, from the ARIA pattern and not from the code. A wide one: after any sequence of the control's own keys, the node agrees with its getters.
- One test that no public control in src/components lacks an impl, so that the next new control cannot be forgotten; helpers that are no controls are listed by name with the reason.
Check: cargo test -p vitrum --test selfcheck_access_compound
Expected size: about 250 lines plus tests.
Stop rule: if a control lacks a getter you need, list it and stop; do not add it yourself.
