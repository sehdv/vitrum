# Fixed after a builder's own attack (for the Falsifier)
- src/sensor.rs, WatchState::next_due: never earlier than the latest time seen
- src/backdrop_grid.rs calmest: ties at 1e-6 with f64 sums; ink: middle grey from the relative luminance (the first rule was wrong on strong colours)
- src/calm.rs time not yet drawn is kept as dt / seconds, so a change of seconds does not replay it
- src/grid_reader.rs:130 crop start limited to just beyond the source (far crops were black)
