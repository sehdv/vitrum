Goal: Add Home, End, PageUp, PageDown and Delete to KeyCode
Owns: src/keybind.rs, tests/selfcheck_keycodes.rs
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-keyboard
Read first: openspec/changes/keyboard/design.md.
Do not touch: committed selfcheck_ tests, other production files. In src/lib.rs and ci.yml other builders may add lines at the same time: insert only yours.
Stop rule: report a wrong or unclear spec instead of guessing.

Proofread: no

Add the five variants with one doc line each where the enum lists its keys. Shortcut and ShortcutRegistry work with them unchanged. Test: each new key binds and resolves, with and without modifiers, and is distinct from every other key.

Check: `cargo test -p vitrum --test selfcheck_keycodes`.
Expected size: 5 lines plus one test.
