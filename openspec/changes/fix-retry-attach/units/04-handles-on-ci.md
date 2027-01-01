Goal: the handle check of a failed attach measures only what vitrum leaks, also on the CI machine.
Owns: src/dcomp.rs, src/tests/selfcheck_dcomp_taken.rs

Worktree: `C:/Users/vsehd/github/vitrum-wt/fix-retry-attach`. Another builder works here on src/engine.rs; leave it alone.

Fault: `dcomp::selfcheck_dcomp_handle::an_attach_keeps_no_handle` passes here but fails in CI (Windows Server, software adapter): "taken window: 200 handles over 100 rounds" (src/tests/selfcheck_dcomp_handle.rs:86). Commit 48f2d47 fixed a leak of one handle per failed attach on this machine. Two per round remain there. Not known: whether they are ours.

Steps
1. Read the failing path in src/dcomp.rs for every object and handle that an early return could leave behind; two per round would fit two such objects. Look also at objects that are freed only on a later flush or commit (`ID3D11DeviceContext::Flush`, `IDCompositionDevice::Commit`), which a software adapter may keep.
2. If something of ours is left, fix it. If not, show what the same bare Windows calls leak without vitrum's code, and propose a check that compares both in one process, so that it holds on every machine. Force the software adapter (WARP) in your experiment if you can.
3. Your test spec starts with the cause and its evidence.
Check: `cargo test -p vitrum --lib dcomp::`.
Do not touch: `falsifier_` files and committed `selfcheck_` files; name the lines that would have to change, the lead changes them. Do not commit.
Stop rule: report a wrong or unclear spec instead of guessing.
