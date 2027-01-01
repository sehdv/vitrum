Goal: an app reaches the watches, calm glass and the grid of a window the engine manages, and they survive every new renderer.
Owns: src/engine.rs, src/tests/selfcheck_engine_sense.rs
Callers: src/tests/engine_window.rs (new fields of `ManagedWindow`)

Worktree: `C:/Users/vsehd/github/vitrum-wt/feat-backdrop-sense`.

Facts
- Renderer: `set_watch(id, Option<Watch>) -> bool`, `take_backdrop_events() -> Vec<BackdropEvent>`, `pause_watches()`, `set_calm(CalmParams)`, `set_grid(bool)`, `take_grid() -> Option<BackdropGrid>` (unit 07).
- `EngineCmd` src/engine.rs:43, `SharedSnapshot` :89, `ManagedWindow` :356, the `render_frame` call in `run_worker` about :766. New renderers come from `attach_renderer` in the Attach and AttachImage arms and in both rebuilds of the loop.
- src/engine.rs must stay under 1500 lines (it has 1243).

Interfaces, produces (on `GlassEngine`, each with a doc comment)
- `pub fn set_watch(&self, hwnd: Hwnd, id: WatchId, watch: Option<Watch>)`
- `pub fn set_calm(&self, hwnd: Hwnd, calm: CalmParams)`
- `pub fn set_grid(&self, hwnd: Hwnd, on: bool)`
- `pub fn take_backdrop_events(&self, hwnd: Hwnd) -> Vec<BackdropEvent>`: the events since the last call, oldest first; at most the newest 256 are kept.
- `pub fn backdrop_grid(&self, hwnd: Hwnd) -> Option<BackdropGrid>`: the newest grid while it is on.

Behaviour
- The wanted values are kept per window and given to every renderer it gets: a later attach of the same window, the retry of a failed attach, a lost device, a change of monitor. Look how lenses and effects are kept.
- Given for an unknown window they do nothing, like `set_effects`. Detach and a destroyed window drop values, events and grid.
- Events and grids are collected after each `render_frame`, also when it drew nothing. While a window is paused or hidden its watches are paused once and report nothing; afterwards the first frame counts as a change.
- A new renderer does not repeat old events. Turning the grid off removes the grid at once.
- A window that uses none of it costs nothing more than an empty check per tick.

Tests: src/tests/engine.rs and the selfcheck files beside it show how the worker and its commands are driven without an app. Values kept over a re-attach and a rebuild; the 256 limit; detach; unknown window; grid off; pausing. With a real window only where nothing else can show it, and no wait longer than 5 s.

Check: `cargo test -p vitrum --lib selfcheck_engine_sense`. Run nothing wider.
Do not touch: committed `selfcheck_` and `falsifier_` files. Do not commit.
Stop rule: report a wrong or unclear spec instead of guessing.
Size: about 130 lines of code.
