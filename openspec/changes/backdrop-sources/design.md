# Design

1. **One seam: the frame.** render_frame only needs a texture, its size, the screen rectangle it covers and its changed areas (src/renderer.rs:310-366). A still source hands out the same CapturedFrame, with no capture frame behind it. The shader and the blur stay as they are.
2. **A picture covers the window.** Default area is the window: the picture is scaled to cover it, centred, aspect ratio kept, cropped where it is too long. The other area is a fixed screen rectangle, for a wallpaper: the glass then shows the part behind the window.
3. **A still source costs nothing at rest.** It gives a new frame only after it was set or marked as changed. A moved window is already drawn again (bounds_changed).
4. **The app's texture stays the app's.** The renderer uses the app's device and its immediate context, so every call must come from the thread that uses that context. It never writes to the texture. The app calls backdrop_changed() after drawing.
5. **The mode says it.** CaptureMode gets a variant Still. No window is excluded from anything in this mode, so the window stays visible in screenshots.
6. **Wallpaper is a file read by Windows.** SPI_GETDESKWALLPAPER gives the path, WIC decodes it. No new crate.
7. **Left out:** video files, animated pictures, Direct3D 12 textures, shared handles between processes, a wallpaper per monitor, slideshow changes.
