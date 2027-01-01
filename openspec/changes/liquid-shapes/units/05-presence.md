Goal: Scale the whole glass effect by presence and by the frost gradient
Owns: src/hlsl_sources.rs, src/tests/selfcheck_presence.rs
Callers: src/glass_shader.rs (the #[path] test module line)
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-liquid-shapes
Read first: openspec/changes/liquid-shapes/design.md and specs/liquid-shapes/spec.md.
Do not touch: committed selfcheck_ tests, other production files. Tests build public structs with constructors or ..Default, never with every field listed.
Stop rule: report a wrong or unclear spec instead of guessing.

## Facts
liquid.w = presence m in 0..1. frost_fade = [start.xy, g.xy] in window fractions; g = 0 means no gradient. sample_backdrop shows the sharp capture at frost 0.

## Behaviour
- Gradient: with g not 0, frost = frost * smoothstep(0, 1, dot(uv - start, g)). It applies to the pane only; lenses keep the look's frost.
- m = 0: return fully transparent, shadow included.
- 0 < m < 1: refraction, frost, tint alpha, rim light, relief shift, relief light, cursor sheen, grain, the lens opacity and the drop shadow are multiplied by m; saturation goes to 1 and the bevel absorption to none in the same way. The alpha of the pane is not touched.
- m just above 0 (0.001): inside the pane the image equals the capture within 2/255, on every pattern and with lenses.
- m = 1 without gradient: byte-identical to before.
- Between 0.001 and 1 each step of 0.02 changes no pixel by more than 24/255.

Check: `cargo test -p vitrum --lib glass_shader::`.
Expected size: about 30 lines plus tests.
