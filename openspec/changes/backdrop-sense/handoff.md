# Fixed after a builder's own attack (for the Falsifier)
- src/sensor.rs, WatchState::next_due: never earlier than the latest time seen
