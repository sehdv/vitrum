# Closed without a change to src/

In CI both tests of `tests/falsifier_pr30_r1_keep_lenses.rs` timed out with "a new lens animates: not within 60s", on fix/stale-backdrop and on this branch.

Cause: the engine follows the animation setting of Windows (`GlassEngine::set_follow_system_prefs`), and with animations off a lens jumps to its end state, as its doc comment says. Forcing the setting off on a desktop machine gave the same two messages. The CI machine most likely has it off.

The tests check that lenses are kept, not the setting, so their engine now sets `set_follow_system_prefs(false)`. No check changed.
