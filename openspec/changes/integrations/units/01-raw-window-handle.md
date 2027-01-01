Goal: Take the handle from any window type
Owns: src/interop.rs, tests/selfcheck_raw_window_handle.rs
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-integrations
Read first: openspec/changes/integrations/design.md and specs/integrations/spec.md.
Do not touch: committed selfcheck_ tests, other production files. In src/lib.rs and .github/workflows/ci.yml add only your own lines.
Stop rule: report a wrong or unclear spec instead of guessing.

## Interfaces
Produces: `WindowOf<'a, W: HasWindowHandle + ?Sized>(pub &'a W)` implementing HasRawHwnd, under feature `raw-window-handle` (0.6, optional, default off). A blanket impl for all W would clash with the existing impls; if you find one that compiles and does not block future impls, say so in the spec stop.

## Behaviour
- Win32 handle: its hwnd. Other platforms' handles and errors: None.
- Without the feature the crate builds as before, with no new dependency.
- The integration test file starts with `#![cfg(feature = "raw-window-handle")]`; add `cargo test --features raw-window-handle --test selfcheck_raw_window_handle` to ci.yml.
- Cargo.toml: add only the dependency and feature lines.

Check: `cargo test -p vitrum --features raw-window-handle --test selfcheck_raw_window_handle`
Expected size: about 20 lines plus tests
