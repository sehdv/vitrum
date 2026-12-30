# Glass misses the last change behind it

## Why
Two faults leave glass wrong after the screen goes still:
- When two captured frames arrive between two drawn frames, only the newer one is kept, together with only its list of changed areas (src/wgc.rs:314). A change that only the older frame reported is lost: the pane is not redrawn and shows old content until something else moves.
- The brightness behind a pane is read on the first and then on every 8th drawn frame (src/engine.rs:407). When the screen goes still in between, the light or dark look stays wrong. A look without blur reads the middle of the whole monitor, not of the window (src/renderer.rs:275).

## What Changes
- Changed areas of skipped frames are kept and joined with those of the frame in use.
- The brightness is read once more when drawing stops after an unread frame.
- Without blur, the brightness is read from the part of the screen behind the window.

## Capabilities
### New Capabilities
- `backdrop-freshness`: glass shows and measures what is behind it now.

## Impact
src/wgc.rs, src/engine.rs, src/renderer.rs. No public API change.
