Goal: a renderer hands out the brightness grid of what lies behind its window, without waiting and without work at rest.
Owns: src/renderer.rs, src/tests/selfcheck_grid_renderer.rs
Callers: src/backdrop_feed.rs (one small state struct beside `WatchFeed` and `CalmState`)

Worktree: `C:/Users/vsehd/github/vitrum-wt/feat-backdrop-sense`.

Facts
- `GridReader` in src/grid_reader.rs: `new(device)`, `request(context, source_srv, source_size, uv_rect) -> Result<bool>` (false while one is under way), `try_take(context) -> Result<Option<BackdropGrid>>`, `cancel()`. Nobody uses it yet.
- `render_frame` in src/renderer.rs notes the watches before its early returns; `CalmState::changed` in src/backdrop_feed.rs filters out the echo of our own present. Use the same filter.
- Design: openspec/changes/backdrop-sense/design.md, line "Grid".
- src/renderer.rs must stay under 1500 lines (it has about 1395).

Interfaces, produces
- `pub fn set_grid(&mut self, on: bool)`
- `pub fn take_grid(&mut self) -> Option<BackdropGrid>`: the newest grid not taken yet.

Behaviour
- Off by default; off frees the GPU parts, drops a request under way and a grid not taken.
- The first `render_frame` with a frame after turning it on requests a grid. After that one is requested when something behind the window changed or the window moved, at most every 100 ms. A change that falls into the pause is requested when the pause is over, so the last grid always shows the last picture.
- It works also when the tick draws nothing (early returns, calm held, solid pane). Without changes: no request and no redraw.
- The grid shows the screen behind the window (or the still source), never the calm history or the solid colour, and covers exactly the window's rectangle.
- A failed read is logged once and turns the grid off for this renderer; the glass goes on.
- Results, redraws and presents of `render_frame` stay as they are in every other respect.

Tests (GPU, with still sources as in src/tests/selfcheck_calm_renderer.rs and the other renderer tests there; no wait longer than 5 s)
- halves of a two-coloured still picture give the right cells, also after the window moved over it; off gives none; no second grid at rest; a change inside the pause still arrives; on with a solid pane and with held calm.
- the timing rule on its own, without a GPU, over a table of ticks.

Check: `cargo test -p vitrum --lib selfcheck_grid_renderer`, then once `cargo test -p vitrum --lib selfcheck_calm_renderer`. Run nothing wider.
Do not touch: committed `selfcheck_` and `falsifier_` files. Do not commit.
Stop rule: report a wrong or unclear spec instead of guessing.
Size: about 90 lines of code.
