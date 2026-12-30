Goal: Keep the selected tab when a tab before it is closed
Owns: src/components/tab_strip.rs, tests/selfcheck_close_tab.rs
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-keyboard
Read first: openspec/changes/keyboard/design.md.
Do not touch: committed selfcheck_ tests, other production files. In src/lib.rs and ci.yml other builders may add lines at the same time: insert only yours.
Stop rule: report a wrong or unclear spec instead of guessing.

## The fault
close_tab(index) in src/components/tab_strip.rs does not lower `active` when index < active. The selection then points at the tab after the one that was selected.

## Behaviour
- Closing a tab before the selected one: the same tab stays selected, so its index goes down by one.
- Closing the selected tab, one after it, or the last remaining tab: as today.
- The selection lens glides to the new place as after any change. on_pointer's close zone and on_key go through close_tab and get the fix with it.

Check: `cargo test -p vitrum --test selfcheck_close_tab` and `cargo test -p vitrum --lib components::tab_strip`.
Expected size: 3 lines plus a table test over counts, selected and closed index.
