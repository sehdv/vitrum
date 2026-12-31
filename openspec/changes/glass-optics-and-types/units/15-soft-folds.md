Goal: Soften the image where a surface pattern folds it
Owns: src/hlsl_sources.rs, src/tests/selfcheck_soft_folds.rs
Callers: src/glass_shader.rs (the #[path] test module line)
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-glass-optics
Read first: openspec/changes/glass-optics-and-types/design.md and units/11-smooth-creases.md.
Do not touch: committed selfcheck_ tests, other production files, the look values.
Stop rule: report a wrong or unclear spec instead of guessing.

## The fault
Seen in a real window at e4bb2ac over 1 px lines and text: hammered shows jagged torn outlines, seeded shows bubble rings made of hard coloured dots, diamond shows isolated coloured pixels. The slope is smooth since unit 11, but where the shift changes by more than about one pixel per pixel, neighbouring pixels read places far apart, so a thin sharp line turns into dots. Real glass smears detail there.
Pictures: C:\Users\vsehd\.claude\reports\vitrum-pr20\e4bb2ac\zoom\hammered-x7.png, seeded-x8.png, colour-x7.png.

## Behaviour
- For a pane with a surface pattern: fold = smoothstep(a, b, how far the final relief shift of this pixel is from that of its neighbours, in px per px; use ddx and ddy of the shift). Start with a = 0.6, b = 1.6 and settle the two numbers by measuring.
- The sharp image fades to the blurred one with fold: raise the frost that sample_backdrop gets for the pane to at least 0.35 * fold, for all three colours, without a further texture sample. The clarity that keeps the rim sharp must not undo it on the pattern.
- Where the pattern only shifts or gently stretches the image (fold 0), every pixel is byte-identical to before. So are all looks without a pattern, the rim and the lenses.
- Looks without a blurred image (frost at most 0.01 binds the sharp image as the blurred one) keep working.
- fluted, reeded, cross_reeded and prismatic keep their crisp ribs: at most the 2 px along a groove may change.
- No visible frame-time cost: no new sample, no second evaluation of the pattern.

## Tests the lead insists on
- A measure for "torn" that finds the fault in the old shader: for example pixels that differ by more than 96/255 from at least three of their four neighbours. Backdrop: black 1 px vertical lines every 12 px and diagonal lines on white, with the real blur of the pipeline or a strong box blur bound as the blurred image. hammered, seeded, diamond with their preset values: at least 60 % fewer torn pixels than before; write the numbers before and after into the hand-over. If 60 % cannot be reached, report the best numbers and why.
- The byte-identical cases above.
- No new hard edge: along a crease, the blur weight changes by at most 0.5 per pixel.

Check: `cargo test -p vitrum --lib glass_shader::`. All committed selfcheck_ tests must stay green; if one fails, tune a and b first, then report BLOCKED with the numbers.
Expected size: about 12 lines plus tests.
