Goal: a text area whose bounds are no real numbers still gives valid lenses.
Owns: src/components/text_area.rs, tests/selfcheck_text_area_odd.rs

Worktree: `C:/Users/vsehd/github/vitrum-wt/feat-components`.

Fault: `GlassTextArea` stores its bounds as given (src/components/text_area.rs:71), so `lenses()` returns NaN or infinite values for bounds that hold them. The scroll area, table, combobox, menu, menu bar, code input and spinner hold: do it as they do.

Behaviour
- Every lens is valid (finite, no negative size) for any f32 in any field of the bounds, also when they are changed later. Only the odd field is repaired; good fields keep their values. Good bounds give exactly today's lenses.
- Unit 15 has made `UiRect::hit_test` safe; press, drag, wheel and keys on such bounds do not panic either.
Check: `cargo test -p vitrum --test selfcheck_text_area_odd --test selfcheck_text_area`, then `cargo test -p vitrum --test falsifier_pr25_r1_components` once: all of it.
Size: about 5 lines.
Tests: `tests/falsifier_pr25_r1_components.rs` shows the fault; it must pass as it is. Your own go in the file above.
Do not touch: `falsifier_` files and committed `selfcheck_` files. Other builders work in this worktree on other files of src/components. Do not commit.
Stop rule: report a wrong or unclear spec instead of guessing.
