Goal: a lens is never lost because its window has no renderer at that moment
Owns: src/engine.rs, src/tests/selfcheck_keep_lenses.rs
Worktree: C:\Users\vsehd\github\vitrum-wt\fix-keep-lenses
Read first: openspec/changes/fix-keep-lenses, src/engine.rs:632-650 (SetLens, SetLensSnapped), every place there that makes a renderer, src/lens.rs, src/renderer.rs:139-150.
Do not touch: other production files, committed selfcheck_ files, tests/falsifier_* files.

## Behaviour
- ManagedWindow keeps the wanted lens of each slot (Option<LensSpec>, MAX_LENSES of them). SetLens and SetLensSnapped record it and, with a renderer, do what they do today. A slot out of range is ignored as today.
- Every new renderer gets the recorded lenses with set_lens_snapped before its first frame.
- A new attach of the same window: keep what today's code does with lenses in that case (say what it is) and pin it with a test. Detach forgets them.
- Lenses sent for a window that is not attached stay ignored.

## Tests
- Pure table over orders of set, take away, rebuild and attach, against a small model; one live test with a real window (it must fit on a 1024 x 768 screen): lens set right after attach is in the renderer that draws. One must fail on the present code.
Check: cargo test -p vitrum --lib engine::
Expected size: about 25 lines plus tests.
Stop rule: report a wrong or unclear spec instead of guessing.
