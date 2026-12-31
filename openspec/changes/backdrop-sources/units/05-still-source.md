Goal: a still source hands out frames of a picture or of the app's own texture
Owns: src/still_source.rs, src/tests/selfcheck_still_source.rs
Callers: src/lib.rs (only the mod line)
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-backdrop-sources
Read first: openspec/changes/backdrop-sources/design.md and specs, src/backdrop.rs, src/wgc.rs:50-115 (CapturedFrame::from_texture, set_area) and :337-440, src/d3d.rs:80-130.
Do not touch: other production files, committed selfcheck_ files. The renderer uses this type in the next unit, so it is dead code until then: do not add an allow, say so in the report.

## Behaviour (pub(crate) struct StillSource)
- from_image(image, area: BackdropArea): makes its own D3D device the way MonitorCapture does, and uploads the picture once into a texture the shaders can read (same format as a captured frame).
- from_texture(texture, area): uses the texture's own device and that device's immediate context. It never writes to the texture. A texture the glass cannot read gives a clear CaptureError::Unsupported: no shader-resource bind flag, multisampled, an array, not 2D, or a format other than the 8-bit BGRA/RGBA and half-float ones the shader pass can sample. Say in your spec which formats you accept and why.
- device(), context(): what the renderer draws with.
- try_latest_frame(window: ScreenRect) -> Option of CapturedFrame: a frame after creation, after set_image, and after mark_changed; None otherwise. Its changed areas are None ("all of it").
- frame area: BackdropArea::Window gives cover_rect of the current window, so a resized or moved window needs a fresh area without a new upload; BackdropArea::Screen gives the fixed rectangle. Say in your spec how the renderer learns the new area when only the window moved (render_frame keeps last_frame and draws when bounds changed); a function area_for(window) is enough if it fits.
- set_image with a picture of the same size reuses the texture; another size makes a new one.
- readback of a screen rectangle for the brightness reading works like MonitorCapture::readback_screen_rect on the part of the picture behind that rectangle, for 8-bit formats; other formats give an error, not wrong numbers.
- A lost device is reported as an error the way MonitorCapture reports it.

## Tests the lead insists on
- WARP or the real device, whichever the existing tests in src/ use; no window and no screen capture anywhere.
- Upload and read back: every pixel equals the picture, also for odd sizes and 1x1.
- Frames: one after creation, none after that, one after each change, never two.
- The app's texture is byte-identical before and after frames and readbacks.
- Each refused texture kind gives an error, not a panic.
- Readback of a rectangle partly or wholly outside the picture's area behaves as MonitorCapture's does for a rectangle partly or wholly off the monitor.

Check: cargo test -p vitrum --lib still_source::
Expected size: about 150 lines plus tests.
Stop rule: report a wrong or unclear spec instead of guessing.
