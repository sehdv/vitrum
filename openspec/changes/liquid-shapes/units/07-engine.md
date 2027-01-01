Goal: Offer liquid parameters on the engine and keep them across re-attachment
Owns: src/engine.rs, tests/selfcheck_liquid_engine.rs
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-liquid-shapes
Read first: openspec/changes/liquid-shapes/design.md and specs/liquid-shapes/spec.md.
Do not touch: committed selfcheck_ tests, other production files. Tests build public structs with constructors or ..Default, never with every field listed.
Stop rule: report a wrong or unclear spec instead of guessing.

## Facts
Commands and ManagedWindow are in src/engine.rs. The renderer is rebuilt after a monitor change and after a failure, and is None while the window is hidden.

## Interfaces (produces)
```rust
impl GlassEngine { pub fn set_liquid(&self, hwnd: Hwnd, liquid: LiquidParams) }
```
## Behaviour
- The value is stored in ManagedWindow and handed to every new renderer of that window, in every place that attaches one.
- An unknown window is ignored. A call while the window is hidden takes effect when it is shown.
- The existing tests in engine.rs that open their own window show how to test re-attachment.

Check: `cargo test -p vitrum --lib engine::` and `cargo test -p vitrum --test selfcheck_liquid_engine`.
Expected size: about 35 lines plus tests.
