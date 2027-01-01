Goal: a repeated pointer move at the same point does not undo the highlight that keys set in the combobox.
Owns: src/components/combobox.rs, tests/selfcheck_combobox_move.rs

Worktree: `C:/Users/vsehd/github/vitrum-wt/feat-components`.

Fault: every Move event highlights the row under the pointer (src/components/combobox.rs:182), also when the pointer has not moved. Windows repeats moves. With the mouse resting on the open list the highlight jumps back from the row chosen by keys, and Enter picks the wrong option. src/components/menu.rs and menubar.rs already guard against it: do it the same way.

Behaviour
- Only a move to another point takes the highlight from the keys; then the row under the pointer has it again. The list opening, filtering or scrolling under a resting pointer changes nothing by itself beyond what it does today.
- Press and release stay as they are.
Check: `cargo test -p vitrum --test selfcheck_combobox_move --test selfcheck_combobox`, then `cargo test -p vitrum --test falsifier_pr25_r1_components` once (a_repeated_move_, only_a_real_move_).
Size: about 6 lines.
Tests: `tests/falsifier_pr25_r1_components.rs` shows the fault; it must pass as it is. Your own go in the file above.
Do not touch: `falsifier_` files and committed `selfcheck_` files. Other builders work in this worktree on other files of src/components. Do not commit.
Stop rule: report a wrong or unclear spec instead of guessing.
