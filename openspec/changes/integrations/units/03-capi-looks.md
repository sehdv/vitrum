Goal: Set looks, shapes and lenses from C
Owns: crates/vitrum-capi/src/looks.rs, crates/vitrum-capi/tests/selfcheck_looks.rs
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-integrations
Read first: openspec/changes/integrations/design.md and specs/integrations/spec.md.
Do not touch: committed selfcheck_ tests, other production files. In src/lib.rs and .github/workflows/ci.yml add only your own lines.
Stop rule: report a wrong or unclear spec instead of guessing.

Needs unit 02; in its lib.rs add only the `mod` and `pub use` lines.

## Interfaces
- repr(C) structs, each with `size: u32` first: `VitrumLook` (all numbers of LookParams; tint colour as `has_tint_color: u32` and `tint_color: [f32; 3]`; tone and pattern as repr(u32) enums), `VitrumShape` (kind, x, y, width, height, corner_radius, squircle_power), `VitrumLens` (all of LensSpec), `VitrumOptions` (look, shape, shadow values, cursor_sheen, quality).
- `vitrum_look_init`, `vitrum_look_preset(name, out)`, `vitrum_shape_init`, `vitrum_lens_init`, `vitrum_options_init`.
- `vitrum_set_look(engine, look, animate: u32)`, `vitrum_attach_with(engine, hwnd, options)`, `vitrum_set_window_options(engine, hwnd, options)`, `vitrum_set_lens(engine, hwnd, slot: u32, lens, animate: u32)` (null lens removes it).

## Behaviour
- Enums from C arrive as u32 and are checked: an unknown number gives BAD_VALUE, never an invalid Rust enum.
- size 0 or over today's size gives BAD_SIZE; a smaller size reads only whole fields inside it, the rest stay at their default. Read with unaligned reads of exactly `size` bytes.
- Every preset goes to VitrumLook and back to LookParams without loss.
- A slot out of range gives BAD_VALUE.

Check: `cargo test -p vitrum-capi --test selfcheck_looks`
Expected size: about 260 lines plus tests
