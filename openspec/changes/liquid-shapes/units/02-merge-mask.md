Goal: Translate a slot mask into a mask of packed lenses
Owns: src/lens.rs, tests/selfcheck_merge_mask.rs
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-liquid-shapes
Read first: openspec/changes/liquid-shapes/design.md and specs/liquid-shapes/spec.md.
Do not touch: committed selfcheck_ tests, other production files. Tests build public structs with constructors or ..Default, never with every field listed.
Stop rule: report a wrong or unclear spec instead of guessing.

## Facts
`LensBank::pack_gpu` (src/lens.rs) skips empty, nearly transparent (opacity <= 0.002) and tiny lenses, so the index in the GPU array is not the slot number.

## Interfaces (produces)
```rust
impl LensBank { pub fn packed_mask(&self, slots: u16) -> u32 }
```
Bit i of the result is set when the lens at index i of `pack_gpu().0` comes from a slot whose bit is set in `slots`.

## Behaviour
- Uses the same rule as pack_gpu to decide which lenses are packed: share it, do not copy it. pack_gpu's output stays the same.
- An empty bank or `slots == 0` gives 0. No bit at or above the packed count is ever set.

Check: `cargo test -p vitrum --test selfcheck_merge_mask` and `cargo test -p vitrum --lib lens::`.
Expected size: about 25 lines plus tests.
