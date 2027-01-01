Goal: glass effects stand still while the panes follow Windows and animations are off
Owns: src/engine.rs, src/tests/selfcheck_still_effects.rs
Worktree: C:\Users\vsehd\github\vitrum-wt\feat-effects
Read first: src/engine.rs (Looks::still and its use near 397-413, attach_renderer, the SetEffects, SetFollowSystemPrefs and prefs-refresh paths), src/effects.rs (speed 0 stands still and costs no redraw), src/tests/selfcheck_still.rs, src/tests/engine_still.rs, the effect tests at the end of the 2026 additions in src/tests/engine.rs.
Do not touch: other production files (another builder edits src/renderer.rs in this worktree now), committed selfcheck_ files, tests/falsifier_* files.

## Behaviour
- While Looks::still() is true every renderer gets the window's effects with speed 0: set before, set meanwhile, or given to a new renderer. ManagedWindow keeps the wished effects unchanged.
- When it turns false, by the setting or by set_follow_system_prefs(false), the wished speed is back without a new set_effects. Changes take effect within the second that the other settings take.
- Without following, or with animations on, nothing changes.
- Also correct the sentence about still movement at set_follow_system_prefs so that it names the effects.

## Tests
- Any sequence of attach, set effects, follow on and off, animations on and off against a small model of what the renderer must have been given; find a way to see it like the sent field of ManagedWindow does, with cfg(test) only.
- Live, skipped without capture: film effects moving, animations off, no frame is drawn any more.
Check: cargo test -p vitrum --lib selfcheck_still_effects
Expected size: about 20 lines plus tests.
Stop rule: report a wrong or unclear spec instead of guessing.
