# Design

- `raw-window-handle` 0.6 is an optional dependency, off by default, so nobody pays for it unasked.
- The C interface lives in its own workspace member, `crates/vitrum-capi` (cdylib and rlib). The main crate gets no `extern` code.
- Rules of the C interface:
  - Every function returns a `VitrumResult` (0 is OK), except the ones that only free or count.
  - Every struct begins with `size`, set by `vitrum_*_init`. A smaller size than today's is an older app: missing fields take their default. A larger one than known is refused. The `init` functions take the size too and never write past it. Structs point to other structs instead of holding them, so each can grow.
  - A Rust panic never crosses the border: it becomes `VITRUM_RESULT_PANIC`.
  - Null pointers give `VITRUM_RESULT_NULL`; text is UTF-8 and ends with 0; no memory changes owner except the engine.
  - Every function may be called from any thread, as in Rust. An app frees the engine once, after its last call.
- The header (cbindgen) and the C# file (csbindgen) are made from the source and kept in the repo; a test makes them again and compares.
