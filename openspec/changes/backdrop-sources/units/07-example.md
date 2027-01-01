Goal: an example shows glass over a picture, the wallpaper and the app's own texture
Owns: examples/m14_picture.rs
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-backdrop-sources
Read first: examples/m13_access.rs or another example for the form, openspec/changes/backdrop-sources/design.md.
Do not touch: files in src/ and tests/.

## Behaviour
- Scenes picture, wallpaper, texture, 4 s each; --scene <name> holds one for another 10 s; unknown name: exit code 2. Same form as the other examples.
- picture: a drawn picture made in code (no file, no foreign material), glass with attach_image over it. wallpaper: BackdropArea::Screen over the monitor, so the glass shows the part behind the window; no wallpaper set: say so and go on. texture: a moving pattern the example draws into its own D3D11 texture, backdrop_changed after each step, at about 30 steps a second.
- Print the number of drawn frames per scene, so that a still scene can be seen to draw nothing at rest.
Check: cargo check -p vitrum --example m14_picture
Expected size: about 220 lines.
Stop rule: a fault in src/ goes in the report; do not work around it.
