Goal: closing the effects example early is not a failure
Owns: examples/m12_effects.rs
Worktree: C:/Users/vsehd/github/vitrum-wt/feat-effects
Do not touch: anything else; another builder works on src/hlsl_sources.rs.

## The fault
After WM_CLOSE the example runs on to the end of the scene and then exits with 1 and "M12 FAIL ... status=None".

## Behaviour
- A window that is closed, or Esc, ends the example within half a second with exit code 0. A real failure (no frame drawn, a status that is not Running while the window is open) still gives 1.
- Look how the other examples end and use the same way.
Check: cargo check -p vitrum --example m12_effects
Expected size: about 15 lines.
