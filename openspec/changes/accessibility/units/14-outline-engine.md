Goal: in high contrast every pane has the window colour and an outline in the text colour
Owns: src/engine.rs, src/tests/selfcheck_high_contrast.rs
Needs: 14a (query_window_text_rgb), 14b (GlassRenderer::set_outline).
Read first: openspec/changes/accessibility/specs/system-preferences/spec.md, struct Looks in src/engine.rs.
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-accessibility
Do not touch: other production files, committed selfcheck_ files.
Stop rule: report a wrong or unclear spec instead of guessing.

## The fault
effective_look_for_prefs keeps the app's tint_color at 0.88 or more, and the renderer lays it over the window-colour texture. In high contrast a dark preset under a light theme then shows a dark pane instead of the window colour the spec demands.

## Behaviour
- While following and in high contrast, the look sent to a renderer has tint_color = the window colour, so the drawn fill is the window colour; the wished look is kept and comes back bit for bit afterwards.
- In the same state every renderer gets set_outline(GlassOutline::new(window text colour, 2.0 * the window's scale)); otherwise the default (none). It is set again after a renderer is made anew, and when the text colour, the window's scale or the setting changes. src/dpi.rs has the scale.
- With transparency off but no high contrast: as today, no outline.
- src/engine.rs stays below 1500 lines.

## Tests
- The pure parts of Looks over all presets and themes; the drawn fill of a pane read back on WARP or a live renderer equals the window colour within 1 level, and outline against fill has at least the contrast of the two system colours.
- If a committed selfcheck_ test pins the old tint in high contrast, stop and report the line.
Check: cargo test -p vitrum --lib engine::
Expected size: about 40 lines plus tests.
