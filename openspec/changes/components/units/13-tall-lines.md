Goal: Up and Down in the text area go to the neighbouring line whatever the line heights.
Owns: src/components/text_area.rs, tests/selfcheck_text_area_lines.rs

Worktree: `C:/Users/vsehd/github/vitrum-wt/feat-components`.

Fault: src/components/text_area.rs:327 looks for the next line one height of the current line away from its middle. `TextLayout::caret` gives each line its own height, so from a line at least twice as tall as its neighbour the point lands past it: with heights 40, 20, 20, Down goes from the first line to the third.

Behaviour
- Down goes to the line right below, Up to the line right above, for any mix of heights, with and without Shift; the kept x, the first and the last line stay as they are.
- The point looked up lies just past the edge of the current line, so that it also holds for very low lines and large y values.
Check: `cargo test -p vitrum --test selfcheck_text_area_lines --test selfcheck_text_area`, then `cargo test -p vitrum --test falsifier_pr25_r1_components` once (down_from_, up_and_down_).
Size: about 5 lines.
Tests: `tests/falsifier_pr25_r1_components.rs` shows the fault; it must pass as it is. Your own go in the file above.
Do not touch: `falsifier_` files and committed `selfcheck_` files. Other builders work in this worktree on other files of src/components. Do not commit.
Stop rule: report a wrong or unclear spec instead of guessing.
