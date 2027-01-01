Goal: every taper in the glass shader is drawn with the width that is written
Owns: src/hlsl_sources.rs, src/tests/selfcheck_compiled_widths.rs
Callers: src/glass_shader.rs (only the #[cfg(test)] #[path] mod line for the new test file)
Worktree: C:/Users/vsehd/github/vitrum-wt/feat-glass-optics
Do not touch: other production files, committed selfcheck_ files.

## The fault (measured)
- D3DCompile at D3DCOMPILE_OPTIMIZATION_LEVEL3 (src/shader.rs:108-120) gives wrong weights for smoothstep(0.0, 0.25, d2 - d1) and for 0.20, on the hardware device and on WARP alike. 0.24, 0.26 and 0.2500001 are right.
- src/hlsl_sources.rs:254 (pebbled) uses 0.25, so pebbled is drawn wrong today: its largest step is 5.39 px instead of 3.00.
- src/hlsl_sources.rs:343 smoothstep(0.0, 0.25, edge_t) (the rim) uses the same literal and is unchecked.

## Behaviour
- Find what the compiler does wrong (compare the bytecode listing from D3DDisassemble of the right and the wrong width) and say it in the report in two sentences.
- Write the affected lines so that the compiler gets them right for a reason, not by a rounding accident. If a safe form exists (for example a small function that hides the constant, or a different but equal expression), use it at every smoothstep in the shader that takes a literal width and is affected.
- Pebbled then matches a CPU model of 0.25. Every other pattern and the rim render byte for byte as before if they were right before; if the rim was wrong too, it is fixed as well and the report says how much it changes.
- Changing the optimisation level for the whole shader is not wanted: it changes the cost of every pixel. Report it if nothing else works.
- The line that starts with "float fold = smoothstep(0.8, 1.8," stays character for character.

## Tests
- For each taper in the shader with a literal width: the drawn weight against a CPU model over at least 6 scales, on WARP.
- A guard against the fault coming back: the same check for pebbled and hammered with the width replaced in the source text by 0.12, 0.15, 0.20, 0.25, 0.30.

Check: cargo test -p vitrum --lib glass_shader::
If a committed test pins the wrong picture, stop and report the line and the numbers. Do not edit it.
Expected size: a few lines plus tests.
Stop rule: report a wrong or unclear spec instead of guessing.
