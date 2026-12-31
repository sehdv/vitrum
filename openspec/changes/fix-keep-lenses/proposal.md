# Keep lenses that arrive before the renderer

## Why
The engine hands a lens straight to the window's renderer. When there is none yet, or it is being rebuilt, the lens is lost and nothing sends it again: seen in a real window, all components had no glass in 3 of about 10 starts.

## What
The engine remembers the last wanted lens of every slot for each window and gives them to each new renderer.
