Goal: the access example can be used with the keyboard
Owns: examples/m13_access.rs
Worktree: C:/Users/vsehd/GitHub/vitrum-wt/feat-accessibility
Do not touch: anything else.

## The faults (seen in a real window)
- Arrow keys, Space and Enter do nothing; the example handles only Tab and Esc.
- No component has a label, and unselected radio and tab options cannot be seen; a disabled slider looks enabled and a ticked box like an unticked one.
- "--seconds 2 extra" is accepted; it must be refused like other wrong arguments.

## Behaviour
- Hand every key press to the scene's focused component with the library's own key functions (read how src/focus.rs, src/keybind.rs and the components take keys). Space and Enter press, arrows change values and selections, and what a screen reader reads changes with it.
- Draw plain labels and state marks with GDI or what the other examples use, so that every option and state can be told apart: on and off, chosen and not, disabled dimmed.
- A component that the library cannot operate by keys goes in the report, not around it.
Check: cargo check -p vitrum --example m13_access
Expected size: about 90 lines.
Stop rule: report a wrong or unclear spec instead of guessing.
