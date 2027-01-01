Goal: a real window with glass controls that a UI Automation client can read and use
Owns: examples/m13_access.rs, tests/selfcheck_access_real_window.rs
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-accessibility
Read first: openspec/changes/accessibility/design.md and specs, src/access.rs, src/access_window.rs, src/access_actions.rs, examples/m11_liquid.rs (form of an example), the existing tests of the window adapter.
Do not touch: files in src/, committed selfcheck_ files. Never move the user's focus or press real keys: use only UI Automation patterns on your own window.

## The example
- A window with about eight different controls (for example button, switch, slider, checkbox, radio group, tabs, text or search field if it offers a node, a progress bar) drawn with the glass engine, offered through AccessWindow, whose actions change the controls and are printed.
- Keyboard: Tab moves through the controls and the reported focus follows. Closes with Esc.
- --seconds <n> closes it by itself, for a test run by hand.

## The test (its own hidden-safe window; a second thread or process is the client through the Windows IUIAutomation interface)
- Every control is found with the right name, control type, value or state, and a screen rectangle inside the window.
- Using it through its pattern (Invoke, Toggle, RangeValue.SetValue, SelectionItem.Select) reaches the app as an action, and after the app applied it the client reads the new state.
- A control that is removed disappears from the tree; a disabled one says so.
- Each wait has a deadline and the test cannot hang. If the machine has no UI Automation, print SKIPPED to stderr.
- If UI Automation needs a feature of the windows crate that Cargo.toml does not have, add it only under [dev-dependencies] and name it in the report.

Check: cargo test -p vitrum --test selfcheck_access_real_window, then cargo check --example m13_access
Expected size: about 200 lines example, about 250 lines test.
Stop rule: a fault in src/ goes in the report with file, line and failing case; do not work around it in the example.
