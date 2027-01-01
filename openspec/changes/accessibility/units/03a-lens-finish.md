Goal: a lens bank can jump to where its movements would end
Owns: src/lens.rs, src/tests/selfcheck_lens_finish.rs
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-accessibility
Do not touch: other production files, committed selfcheck_ files, existing tests.

## Behaviour
- pub(crate) fn finish(&mut self) -> bool on LensBank: every spring sits on its target with zero velocity, lenses that were fading out are gone, and is_animating() is false afterwards. It returns true when anything it shows changed.
- On a bank at rest it changes no bit and returns false. An empty bank returns false.
- What it shows equals what step() with many small steps ends at, within the springs' own rest tolerance.
- Lenses set afterwards animate as usual.
- Declare the test file in src/lens.rs with #[cfg(test)] #[path] mod. Until 03b uses finish(), it is dead code in a normal build: do not add an allow for it, say so in the report.

Check: cargo test -p vitrum --lib lens::
Expected size: about 20 lines plus tests.
Stop rule: report a wrong or unclear spec instead of guessing.
