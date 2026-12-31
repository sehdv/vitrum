Goal: Draw a pane over a flat colour instead of the backdrop
Owns: src/hlsl_sources.rs, src/tests/selfcheck_solid.rs
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-accessibility
Read first: openspec/changes/accessibility/design.md and the matching file under specs/.
Do not touch: committed selfcheck_ tests, other production files. In src/lib.rs, Cargo.toml and ci.yml add only the lines your unit needs.
Stop rule: report a wrong or unclear spec instead of guessing.

Not before the shader work of the liquid-shapes change is merged into this branch. The Rust side of the constant (src/glass_shader.rs) is unit 01c.
