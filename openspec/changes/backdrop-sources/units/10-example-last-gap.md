Goal: the picture example has no blank moment at the last scene change and at the end
Owns: examples/m14_picture.rs
Worktree: C:/Users/vsehd/GitHub/vitrum-wt/feat-backdrop-sources
Do not touch: anything else.

## The faults (measured in a real window)
- Wallpaper to texture: the window is flat dark for about 66 ms, 4 screen frames.
- It is flat dark for 0.2 to 0.3 s before it closes.

## Behaviour
- For the texture scene make the second window beside the first (same place and size), let it draw its first frame, then show it and close the first; or another way without a gap. No flat dark frame between scenes.
- At the end hide the window first, then drop the renderer.
Check: cargo check -p vitrum --example m14_picture
Expected size: about 25 lines.
Stop rule: report a wrong or unclear spec instead of guessing.
