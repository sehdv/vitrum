# Design

- The rules are plain Rust without Windows calls: `src/sensor.rs` (watches), `src/backdrop_grid.rs` (grid). The renderer feeds them.
- Watches use the changed areas that Windows reports with each frame. They need the fix in branch fix/stale-backdrop, which keeps the areas of skipped frames; merge it in before unit 03.
- A frame that does not report areas counts as changed everywhere.
- The renderer notes areas before its early returns, so a watch works while nothing is drawn.
- Grid: the part behind the window is shrunk on the GPU to 64 x 36 px and read back without waiting: the copy of one tick is read in a later one. Each cell is 4 x 4 of those px; busyness is the spread of their brightness.
- Calm: a history picture, 16 bit per channel, moves towards the current blur: `alpha = 1 - exp(-dt / tau)`. It is handed to the glass shader in place of both pictures, so clear glass becomes slightly frosted when calm. Work stops when the rest is under 1/512.
- Off by default; a window without watches, grid and calm does no extra work.
