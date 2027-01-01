Goal: Keep a C header and a C# file that match the source
Owns: crates/vitrum-capi/tests/selfcheck_bindings.rs
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-integrations
Read first: openspec/changes/integrations/design.md and specs/integrations/spec.md.
Do not touch: committed selfcheck_ tests, other production files. In src/lib.rs and .github/workflows/ci.yml add only your own lines.
Stop rule: report a wrong or unclear spec instead of guessing.

Needs units 02 and 03. Files you create: crates/vitrum-capi/include/vitrum.h, crates/vitrum-capi/csharp/Vitrum.g.cs, crates/vitrum-capi/cbindgen.toml.

## Behaviour
- Dev-dependencies cbindgen and csbindgen at their newest versions (look them up with `cargo info`).
- The test makes both files in memory or in a temp folder and compares them with the kept ones; line ends count as equal. On a difference it says how to renew them: `VITRUM_WRITE_BINDINGS=1 cargo test -p vitrum-capi --test selfcheck_bindings`.
- The header compiles as C and C++ (`extern "C"`, include guard, stdint types) and carries the doc comments. No name without the prefix `vitrum`/`Vitrum`/`VITRUM`.
- C#: namespace Vitrum, class NativeMethods, DLL name `vitrum_capi`.

- Handed over by unit 03: no function signature uses VitrumTone, VitrumPattern, VitrumShapeKind or VitrumQuality (the struct fields are u32), so both generators must be told to include them. The four `*_init` functions and `vitrum_look_preset` take `size: u32`; `VitrumOptions` holds pointers to the look and shape.

Check: `cargo test -p vitrum-capi --test selfcheck_bindings`
Expected size: about 60 lines of test
