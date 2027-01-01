# Glass over a still screen keeps drawing

## Why
Presenting the glass window, although it is excluded from the capture, makes Windows deliver a new captured frame whose changed area is the glass rectangle. The renderer takes that as a change behind the window, draws and presents again. Over a still screen this repeats 14 to 16 times a second (627 of 648 draws in the measurement had no other cause), although the promise is no GPU work at rest.

## What Changes
- A frame that may be only the echo of our own present is compared with the pixels drawn last. When they are the same, nothing is drawn.

## Capabilities
### Modified Capabilities
- `backdrop-freshness`: at rest nothing is drawn.

## Impact
A new module for the comparison, src/renderer.rs. No public API change. One extra texture of the size of the window with its blur margin.
