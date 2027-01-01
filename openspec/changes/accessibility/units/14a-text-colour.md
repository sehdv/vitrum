Goal: the colour of window text can be read from Windows
Owns: src/system_prefs.rs, src/tests/selfcheck_window_text.rs
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-accessibility
Do not touch: other production files, committed selfcheck_ files.
Stop rule: report a wrong or unclear spec instead of guessing.

## Behaviour
- pub(crate) fn query_window_text_rgb() -> [f32; 3], next to query_window_rgb and in the same form (GetSysColor(COLOR_WINDOWTEXT), decode_colorref).
- Tests: equals GetSysColor decoded by hand in the test, all parts within 0..=1; differs from the window colour on this machine's theme only if Windows says so (compare the raw values).
Check: cargo test -p vitrum --lib system_prefs::
Expected size: about 10 lines plus tests.
