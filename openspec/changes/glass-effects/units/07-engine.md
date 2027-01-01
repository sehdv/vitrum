Goal: Set effects per window from the engine
Owns: src/engine.rs, tests/selfcheck_effects_engine.rs
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-effects
Read first: openspec/changes/glass-effects/design.md and specs/glass-effects/spec.md.
Do not touch: committed selfcheck_ tests, other production files. In src/lib.rs and .github/workflows/ci.yml add only your own lines.
Stop rule: report a wrong or unclear spec instead of guessing.

Needs unit 06.

## Interfaces
Produces: `GlassEngine::set_effects(&self, hwnd: Hwnd, effects: GlassEffects)`; copy set_liquid all the way: command, stored value, attach_renderer, re-attach, recovery.

## Behaviour
- Kept until detach; survives a renderer rebuild and a move to another monitor; dropped on detach.
- Unknown window: no effect, no panic.
- Values are stored as given and sanitized where they are used.

Check: `cargo test -p vitrum --lib engine:: && cargo test -p vitrum --test selfcheck_effects_engine`
Expected size: about 30 lines plus tests
