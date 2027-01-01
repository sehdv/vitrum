Goal: a compact sidebar held open by the pointer offers screen readers no action that does nothing.
Owns: src/access_navigation.rs, tests/selfcheck_access_sidebar_hover.rs

Worktree: `C:/Users/vsehd/github/vitrum-wt/feat-accessibility`.

Fault: such a sidebar is described as expanded and offers Collapse (src/access_navigation.rs:68), but nothing carries it out: Left does nothing in compact mode, `set_mode(Compact)` keeps the hover, and `toggle()` pins it open.

Behaviour
- It is still described as expanded, since that is what is seen, and offers neither Collapse nor Expand while only the pointer holds it open. In every other state the node is as today: exactly one of the two, and it does what it says.
- No change in src/components/sidebar.rs unless the state cannot be read from outside: then say so in the spec.
Check: `cargo test -p vitrum --test selfcheck_access_sidebar_hover --test selfcheck_access_navigation`, then `cargo test -p vitrum --test falsifier_pr28_r1_accessibility` once (a_sidebar_, expand_and_).
Size: about 3 lines.
Tests: `tests/falsifier_pr28_r1_accessibility.rs` shows the fault; it must pass as it is. Your own go in the file above.
Do not touch: `falsifier_` files and committed `selfcheck_` files. Other builders work in this worktree on other files. Do not commit.
Stop rule: report a wrong or unclear spec instead of guessing.
