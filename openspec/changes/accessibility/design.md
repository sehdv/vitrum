# Design

## Following the settings
The worker wakes at least every 33 ms, so it reads the settings itself when a second has passed. A message window or registry notification would need a second thread. One read is two registry values, two SystemParametersInfo calls and one DWM call.

The engine keeps the look the app asked for. The adapted look is made at the point where a look goes to a renderer, so switching a setting back restores the glass exactly.

## Solid panes
A full tint still lets 32 to 52 % of the backdrop through (src/look.rs:455), and lenses sample the backdrop again on top. So a solid pane reads a 1x1 texture of the solid colour instead of the screen picture. Tint, edges and lenses work as before, the shader does not change, and nothing of the screen can show. effective_look_for_prefs keeps its results.

## Accessibility tree
AccessKit's own Node and Role are used and re-exported. A type of our own would only repeat them.
The app gives each control the id it already uses with FocusManager, and its bounds. The tree sends all nodes on each update: a window has tens of controls, and AccessKit compares them itself.
The adapter changes the window procedure. It must be made on the window's thread before the window is shown; AccessKit panics otherwise, so our constructor checks and returns an error.

## Decisions
| Decision | Reason |
|---|---|
| A plain dependency, no cargo feature | the crate has no features; one more switch would need its own CI job |
| Bounds come from the app | most controls have no bounds getter, and the app already hands them to FocusManager |
| No high-contrast outline here | needs a new shader value; it comes after the shader work of the earlier changes is merged in |
