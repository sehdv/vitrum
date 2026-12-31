# Design

- The effects have their own type, `GlassEffects` in `src/effects.rs`, and their own shader buffer at `b1`. `GlassConstants` stays 960 bytes and `LookParams` keeps its fields.
- With all strengths 0 the picture is identical, bit for bit, to the one before.
- Every formula is our own, from the physics: no shader code from elsewhere.
- **Thin film**: reflectance per colour `R = sin^2(2 pi n d cos_t / lambda)`, with n = 1.33, lambda = 630, 532 and 465 nm, d = film thickness in nm. `d` varies slowly over the pane. The result blends the colour towards `R` itself (`col + 0.75 * a * (R - col)`, `a` the film strength, stronger towards the edge), so it shows equally strongly on black, grey and white.
- **Water light**: the light lies on the borders between slowly moving cells, bent by a few sines, which gives a net of thin curves (units/04b-water-net.md).
- **Moving grain**: the grain pattern is drawn anew for each of 64 frame numbers; frame 0 is the still pattern.
- **One phase**: all movement comes from one phase in `0..2 pi`, advanced on the CPU. Each wave uses a whole multiple of it, so the loop has no seam and no precision is lost after days.
- Movement redraws at most 30 times a second, grain alone 12 times. The engine worker already wakes at least that often, so its sleep rule stays. A hidden or covered window does not redraw.
- Effects act on the pane, under the lenses, and follow `presence`.
- Later, when merged with the accessibility branch: no movement when Windows animations are off, no effects on a solid pane.
