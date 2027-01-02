# Calm glass under a solid pane and over pictures

Goal: calm glass lets a solid pane rest, and over a picture it shows the same part as live glass at any scale and place.
Owns: src/renderer.rs
Callers: src/renderer_sense.rs, src/calm.rs, src/still_source.rs

Worktree: `C:/Users/vsehd/github/vitrum-wt/feat-backdrop-sense`. Another builder works in another worktree on src/backdrop_feed.rs, src/same_pixels.rs, src/sensor.rs and the calls of `note_with`, `changed_behind`, `read_grid` in src/renderer.rs. Leave those alone.

Faults (tests/falsifier_pr34_r1_sense.rs, locked, reproduces both)
1. While the calm pass settles, every tick sets `dirty` (src/renderer.rs, about line 626). Under a solid pane the pass never runs, so settling never ends and the pane is presented in every tick.
2. Without blur, calm cuts its picture out with `crop_screen_rect_to_texture` (about line 840), which takes screen pixels as texels and clips at the picture's edge. For a still source this holds only at 1:1 with the window wholly inside. Elsewhere it shows another part, stretches the rest, or returns EmptyRegion in every tick.

Behaviour
- A solid pane over calm glass draws its colour once and rests, also with hold and with long times; the true picture returns after it.
- Calm glass at frost 0 over a picture or texture comes to rest at the pixels live glass shows, for every scale and place, also partly or wholly past the edge. Held, it keeps its picture. Calm is not switched off there.
- Calm off: no change, no extra work. Over the live screen: pixels as before.
- src/renderer.rs is at 1498 lines and may not pass 1500: move the calm part of drawing to src/renderer_sense.rs, unchanged, if you need room.
Tests: a new selfcheck file for what the locked tests leave open.
Check: `cargo test -p vitrum --test falsifier_pr34_r1_sense -- solid_pane calm_clear`, `cargo test -p vitrum --lib selfcheck_calm`.
Do not touch committed `falsifier_` and `selfcheck_` files. Do not commit. A short STATUS: SPEC; time matters.
