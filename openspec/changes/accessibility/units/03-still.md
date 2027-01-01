Goal: Show the end state at once when animations are switched off
Owns: src/engine.rs
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-accessibility
Read first: openspec/changes/accessibility/design.md, the files under specs/, and src/access.rs.
Do not touch: committed selfcheck_ tests, other production files. In src/lib.rs, Cargo.toml and ci.yml add only the lines your unit needs.
Stop rule: report a wrong or unclear spec instead of guessing.
Files below src/ use .expect(..), never .unwrap(), tests too (node scripts/lint-quality.mjs).

Not before unit 02: it gives the engine the present settings.

## Behaviour
- While the engine follows the settings and animations_enabled is false: a look transition, a lens target (set_lens and its relatives) and a liquid or presence change show their end state in the next drawn frame. No frame shows a value in between, and nothing keeps the worker awake for a spring.
- A movement already under way when the setting goes off jumps to its end.
- With animations on, or while following is off: exactly as today.
- Springs that components of the app run themselves are the app's own; say so in the doc comment of set_follow_system_prefs.
- Use what the lens bank, the look transition and the liquid state already have for jumping to a value. If one has no such call, stop and say which.

Check: `cargo test -p vitrum --lib engine::`
Expected size: about 40 lines plus tests
