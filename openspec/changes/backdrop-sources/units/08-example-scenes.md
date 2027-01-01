Goal: the picture example changes scenes without a blank window
Owns: examples/m14_picture.rs
Worktree: C:/Users/vsehd/GitHub/vitrum-wt/feat-backdrop-sources
Do not touch: anything else.

## The faults
1. Between the scenes the window is blank, about 0.4 s before the wallpaper: the old renderer is dropped first, and the wallpaper is read and decoded only then.
2. Small dark notches show at the top corners below the title bar.

## Behaviour
- All pictures and the texture are made before the first scene. At a change the new renderer draws its first frame at once after the old one went; a window can hold only one composition target, so no more than about two screen frames may lie between them. The window's own background is a dark colour that suits the glass, not black or white, so that what is left of the gap does not flash.
- Find out where the notches come from (rounded pane in a square client area, or the window's own frame) and remove them the way the other examples do it, for example a window without a title bar.
- A fault that lies in src/ goes in the report.
Check: cargo check -p vitrum --example m14_picture
Expected size: about 30 lines.
