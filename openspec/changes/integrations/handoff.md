# Fixed after a builder s own attack (for the Falsifier)
- .github/workflows/ci.yml clippy step uses bash, so the first command can fail it
- crates/vitrum-capi/tests/selfcheck_bindings.rs:24,:59,:144,:164-184,:260-300 and the pinned versions in its Cargo.toml
- crates/vitrum-capi/src/lib.rs status_code: moved out for the test
