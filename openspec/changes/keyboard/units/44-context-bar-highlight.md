Goal: the highlighted action of the context bar can be drawn and read.
Owns: src/components/context_bar.rs, tests/selfcheck_context_bar_highlight.rs

Fault: `on_key` and `on_pointer` move `hovered` and the `hover_lens` spring, but nothing public returns either, so nobody sees which action Enter would run.

Interfaces, produces:
- `pub fn hovered(&self) -> Option<usize>`
- `pub fn hover_lens(&self) -> Option<LensSpec>`

Behaviour:
- `hovered` is the highlighted action while the bar is open, else `None`.
- `hover_lens` is `None` without a highlight, on a hidden bar and while `bar_lens` is `None`. Otherwise it is the sprung rectangle, with the bar's opacity. Take boosts and tint from a control here that already has such a lens (read `src/components/breadcrumb.rs` and `src/components/dock.rs`).
- The first highlight after the bar was shown, or after there was none, starts on its action and does not glide in from elsewhere. From one action to another it glides.
- The values `on_key`, `on_pointer`, `step` and `bar_lens` return stay as they are.

Tests: 1 to 8 actions at three widths, by key and by pointer; each highlight has its own place inside the bar; none after Leave, hide, Escape and a click; the first highlight does not glide, also after the bar was shown somewhere else.
Size: about 35 lines of code.

Worktree: `C:/Users/vsehd/github/vitrum-wt/feat-keyboard`. Two other builders work here on other files; touch only yours.
Check: `cargo test -p vitrum --test selfcheck_context_bar_highlight --test selfcheck_key_context_bar --test falsifier_pr24_r1_keyboard`. Run nothing wider.
Do not touch: `tests/falsifier_pr24_r1_keyboard.rs` and committed `selfcheck_` files, also not when one fails: report it. Do not commit.
Stop rule: report a wrong or unclear spec instead of guessing.
In the last file only `the_action_enter_would_run_can_be_seen` and `every_highlight_of_the_context_bar_looks_different` belong to this unit.
