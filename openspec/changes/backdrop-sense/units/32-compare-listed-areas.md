# Compare listed areas too

Goal: a watch reports a change only when the pixels in its own area changed, also on frames with a list of changed areas.
Owns: src/backdrop_feed.rs

Fault, seen in a real window (example `m15_sense`): Windows lists areas whose pixels did not change, and areas larger than the change. `WatchFeed::note_with` trusts the list (`Changed::Areas`), so with a resting backdrop both watches report Changed and Still several times in 10 s, and with only the left half moving the watch on the resting right half reports the same as the left one.

Behaviour
- A frame with a list and `pixels`: a watch hears a change only when a listed area (echoes left out as today) touches it, with its margin as the state counts it, and its part of the window differs from the last look. A watch no listed area touches is not compared.
- A comparison that gives no answer counts as a change, and after one such answer the frame asks no more, as in `note_unlisted`.
- The kept copy is renewed only when something differs, so a slow drift that stays under no threshold is never lost; say in STATUS: SPEC how the copy stays right for every watch when only one of them differs.
- Without `pixels` (tests, still sources), when the window moved, and on the first note after a pause: as today.
- No watch: no extra work.
Tests: a new file `src/tests/selfcheck_watch_listed.rs`: a table test of the decision, and a real frame texture with two halves: listed whole window with nothing changed (no events), listed whole window with the left half changed (left only), listed left half and left changed, movement stops (Still for the left), a listed area beside both watches.
Check: `cargo test -p vitrum --lib selfcheck_watch`, then `cargo run -p vitrum --example m15_sense -- --still --seconds 8` twice and `--seconds 17` once: only the left watch reports the movement.
Do not touch committed `selfcheck_` or `falsifier_` files. Commit when the checks pass (fix(sense): ..., src, tests and this file in one commit). Do not push.
Size: about 40 lines. Time matters: a short spec.
