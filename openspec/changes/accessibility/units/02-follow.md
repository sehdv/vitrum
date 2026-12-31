Goal: Let the engine apply the display settings to every window
Owns: src/engine.rs
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-accessibility
Read first: openspec/changes/accessibility/design.md and the matching file under specs/.
Do not touch: committed selfcheck_ tests, other production files. In src/lib.rs, Cargo.toml and ci.yml add only the lines your unit needs.
Stop rule: report a wrong or unclear spec instead of guessing.

## Facts
- query_system_glass_prefs has no caller outside tests.
- Looks go to a renderer in run_worker (transition :263, sample follow-up :421), in handle_cmd (SetGlobalLook :558, vibrancy :580, options :591) and at renderer creation (attach :493, re-attach :306 and :327). Line numbers are from commit 6d29ad4 and have moved: set_liquid (unit of the liquid-shapes change) shows the present shape of the commands and of attach_renderer.
- compute_worker_sleep caps the sleep at 33 ms.

## Produces
- `GlassEngine::set_follow_system_prefs(&self, follow: bool)`. On from the start.
- `GlassEngine::system_prefs(&self) -> SystemGlassPrefs`: the last read values from the shared snapshot. Before the first read: read them in start(), before the worker runs, so the first frame is already right.

## Behaviour
- The worker reads the settings when a second has passed since the last read, only while a window is attached. No timer, no thread, no extra wake-up.
- One helper makes the look for a renderer: the wished look, then vibrancy. Only when the pane is solid, effective_look_for_prefs makes the look instead; otherwise Auto keeps following the backdrop. Next to the look, the same helper gives the solid backdrop: solid_backdrop_for_prefs(look, prefs, query_window_rgb()) from src/system_prefs.rs, handed over with GlassRenderer::set_solid_backdrop (unit 01b). When a pane is solid, vibrancy is left out, so no colour of the screen shows. Every place above uses it. At renderer creation vibrancy is 0, as today; the sample follow-up adds it. The window colour is read and compared together with the settings, because two high-contrast themes can give equal settings. The wished look in win.options.look never holds an adapted one: switching a setting back restores the exact look.
- A change of the settings, or of set_follow_system_prefs, sends the new look to every renderer at once. No change sends nothing: no redraw.
- While following is off, the looks are what they are today, bit for bit, including ToneMode::Auto.
- Attach, re-attach after a monitor change and recovery give the adapted look.
- The reading of the settings goes through a plain function argument or value, so a test can drive the helper without changing the machine's settings. Never write system settings in a test.

## Tests the lead insists on
- The helper: preset times settings times vibrancy 0 and 0.5; back and forth gives the same bits.
- Which calls cause a new look: a table over the commands above with settings on and off.

Check: `cargo test -p vitrum --lib engine::`
Expected size: about 70 lines plus tests. If one second cannot be tested without a wait, put the "is it time" rule in a pure function.
