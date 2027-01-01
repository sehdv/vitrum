Goal: a press outside an active trap hides the focus ring and leaves the focus where it is.
Owns: src/focus.rs, tests/selfcheck_ring_after_press.rs
Proofread: no

Fault: `on_pointer` (src/focus.rs, about line 160) leaves `ring_shown` set when a press hits no member of the active trap. If that press closes the dialog, `pop_trap` draws the ring on the earlier element although the last input was the pointer.

Behaviour:
- Every `Down` hides the ring. Inside a trap a press beside its members still does not change the focused element and still returns `None`.
- The ring of the element that stays focused fades out at once, as after a press on an element.
- A trap closed by the keyboard still shows the ring on the earlier element.
- Move, Up and Leave change nothing.

Tests: a table over trap depth 1 to 3, press places, and closing by pointer or key; the focus is unchanged by the press; Tab afterwards shows the ring again.
Size: about 5 lines of code.

Worktree: `C:/Users/vsehd/github/vitrum-wt/feat-keyboard`. Two other builders work here on other files; touch only yours.
Check: `cargo test -p vitrum --test selfcheck_ring_after_press --test selfcheck_focus --test falsifier_pr24_r1_keyboard ring`. Run nothing wider.
Do not touch: `tests/falsifier_pr24_r1_keyboard.rs` and committed `selfcheck_` files, also not when one fails: report it. Do not commit.
Stop rule: report a wrong or unclear spec instead of guessing.
In the last file only the tests with `ring` in their name belong to this unit.
