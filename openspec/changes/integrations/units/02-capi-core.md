Goal: Start and stop the engine and attach windows from C
Owns: crates/vitrum-capi/src/lib.rs, crates/vitrum-capi/tests/selfcheck_core.rs
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-integrations
Read first: openspec/changes/integrations/design.md and specs/integrations/spec.md.
Do not touch: committed selfcheck_ tests, other production files. In src/lib.rs and .github/workflows/ci.yml add only your own lines.
Stop rule: report a wrong or unclear spec instead of guessing.

New workspace member. You also create crates/vitrum-capi/Cargo.toml (cdylib and rlib, edition 2024, MIT, publish = false, version 0.1.0) and add a `[workspace]` entry to the root Cargo.toml.

## Interfaces
Produces `#[unsafe(no_mangle)] pub unsafe extern "C"` functions:
- `vitrum_abi_version() -> u32` (1).
- `vitrum_engine_start(out: *mut *mut VitrumEngine) -> VitrumResult`, `vitrum_engine_free(engine: *mut VitrumEngine)` (null is fine).
- `vitrum_attach(engine, hwnd: *mut c_void, preset: *const c_char)` (null preset: the default), `vitrum_detach(engine, hwnd)`.
- `vitrum_set_cursor(engine, hwnd, x: f32, y: f32)`, `vitrum_clear_cursor(engine, hwnd)`, `vitrum_set_vibrancy(engine, strength: f32)`.
- `vitrum_window_status(engine, hwnd, out: *mut VitrumWindowStatus)`: a repr(C) enum with one value per kind of WindowStatus plus NOT_ATTACHED.
- `vitrum_preset_count() -> u32`, `vitrum_preset_name(index: u32) -> *const c_char` (static text; null when out of range).
- `VitrumResult`: repr(i32) OK 0, NULL 1, BAD_WINDOW 2, UNKNOWN_NAME 3, BAD_SIZE 4, BAD_VALUE 5, PANIC 6.

## Behaviour
- Each body runs inside catch_unwind through one shared helper, which has its own test with a real panic.
- hwnd null or 0 gives BAD_WINDOW. A window that does not exist is accepted, as in Rust; its status tells.
- Preset names compare as GlassPreset does by name; not UTF-8 gives UNKNOWN_NAME.
- Every `unsafe` has a SAFETY line, every public function a `# Safety` section.
- Tests call the functions as C would, with raw pointers. The engine starts for real; no window needs to be drawn.
- ci.yml: add `cargo test -p vitrum-capi` as its own suite, and add the crate to clippy and rustfmt lines if they name packages.

Check: `cargo test -p vitrum-capi --test selfcheck_core`
Expected size: about 200 lines plus tests
