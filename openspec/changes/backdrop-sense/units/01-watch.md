Goal: Decide when a watched area changed or came to rest
Owns: src/sensor.rs, tests/selfcheck_watch.rs
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-backdrop-sense
Read first: openspec/changes/backdrop-sense/design.md and specs/backdrop-sense/spec.md.
Do not touch: committed selfcheck_ tests, other production files. In src/lib.rs and .github/workflows/ci.yml add only your own lines.
Stop rule: report a wrong or unclear spec instead of guessing.

New module with no Windows calls.

## Interfaces
Produces, public and re-exported in src/lib.rs:
- `WatchId(pub u32)`; `Watch { rect: WatchRect, still_after: Duration, min_change_px: u32 }`; `WatchRect { x, y, width, height: f32 }` in window px; `WatchRect::ALL` is the whole window at any size.
- `BackdropEvent { id: WatchId, kind: BackdropEventKind }`; kind `Changed` or `Still`.
- `WatchState`: `set(&mut self, id, Option<Watch>, now: Instant)`, `note(&mut self, now, window: (u32, u32), changed: Changed<'_>)` with `Changed::Everything` or `Changed::Areas(&[WatchRect])`, `poll(&mut self, now) -> Vec<BackdropEvent>`, `next_due(&self) -> Option<Instant>`, `is_empty(&self) -> bool`.

## Behaviour
- Changed comes once when a resting area changes, not for each frame of a video. Still comes once, `still_after` after the last change that counted.
- A change counts if the changed px inside the rect are at least `min_change_px` (default 16). Overlapping areas count once.
- A new watch starts as if something had just changed, without a Changed event: a Still follows if nothing happens. Setting the same watch again changes nothing; a new rect or time starts it anew.
- Events come in the order of their ids; at most one per watch and poll. Changed and Still falling into the same poll: Still only if the area really is at rest, after an earlier Changed.
- Rect parts outside the window are ignored; an empty or non-finite rect never fires. still_after is limited to 16 ms ..= 1 hour. Time that runs backwards changes nothing.
- At most 64 watches per window; more are refused (`set` returns bool).

Check: `cargo test -p vitrum --test selfcheck_watch`
Expected size: about 170 lines plus tests
