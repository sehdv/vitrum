Goal: the thin film is visible on every backdrop, as a patch that waits for the owner
Owns: src/hlsl_sources.rs, src/tests/selfcheck_effect_film_light.rs
Callers: src/glass_shader.rs (only the #[cfg(test)] #[path] mod line)
Worktree: C:/Users/vsehd/github/vitrum-wt/feat-effects
Do not touch: other production files, committed selfcheck_ files (src/tests/selfcheck_effect_film.rs pins today's formula; its edit needs the owner).

## The fault
src/hlsl_sources.rs:624-640 moves the colour towards a fixed grey of 0.75. On a backdrop near that grey nothing changes: over a light window (about 210 of 255) the film's colours spread by at most 6 of 255, where the backdrop itself has 4. The spec wants visible colours on dark and on light.

## Behaviour
- The grey it moves to depends on the brightness of the colour below: light (about 0.9) on dark, dark (about 0.35) on light, with a smooth change between, chosen so that the distance between colour and target is never below 0.25. No visible jump in a slow black to white gradient behind the pane.
- For every flat grey backdrop from 0 to 1 the film at its default strength spreads the three channels by at least 12 of 255 somewhere in the flat middle, and by at most what black shows today.
- On black it looks as it does today, within 10 of 255. No channel leaves 0..1. film = 0 and presence = 0 stay bit for bit.

## Result
- Expected to fail with your change: only src/tests/selfcheck_effect_film.rs. Anything else failing is a stop.
- Save your whole change as C:\Users\vsehd\.claude\reports\vitrum-pr20\pending\19-film-on-light.patch (new test file included), check that it applies on the committed state, write 19-locked-edits.md beside it (which lines of selfcheck_effect_film.rs change, old and new, why), and put your files back to the committed state.

Check: cargo test -p vitrum --lib effect_film
Expected size: about 5 lines of shader plus tests.
Stop rule: report a wrong or unclear spec instead of guessing.

## Change (approved)
The grey target cannot work: it must cross the brightness of the colour below, and there the film vanishes. Replaces the first two points of Behaviour:
- `col = col + 0.75 * a * (r * r - col)` blends towards the film's own colours. On black it is today's formula; on every flat grey the channels spread as much as on black.
- Default strength is PEARL (0.45).
