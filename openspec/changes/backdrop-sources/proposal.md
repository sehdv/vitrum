# Glass over an image or the app's own texture

## Why
The only backdrop is a live capture of the monitor (src/renderer.rs:137). Where Windows cannot capture, the window gets no glass at all (src/engine.rs, status Fallback). An app that draws its own scene, such as a game or a video player, cannot put glass over it without capturing the screen.

## What Changes
- Glass over a picture: pixels from the app, a picture file, or the desktop wallpaper. No capture, no work while nothing changes.
- Glass over a Direct3D 11 texture that the app draws itself.
- The engine can use a picture when capture is not possible, so the window keeps its glass.

## Capabilities
### New Capabilities
- `backdrop-sources`: where the glass gets its backdrop from.

## Impact
New src/backdrop.rs and src/wallpaper.rs. src/wgc.rs, src/types.rs, src/renderer.rs and src/engine.rs gain additions; present calls keep their signatures and results.
