Goal: Manage focus order, movement, traps and the focus ring
Owns: src/focus.rs, tests/selfcheck_focus.rs
Callers: src/lib.rs (module and re-export of FocusManager, FocusId), .github/workflows/ci.yml (a cargo test --lib focus:: line in the core suite)
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-keyboard
Read first: openspec/changes/keyboard/design.md.
Do not touch: committed selfcheck_ tests, other production files. In src/lib.rs and ci.yml other builders may add lines at the same time: insert only yours.
Stop rule: report a wrong or unclear spec instead of guessing.

## Interfaces (produces)
```rust
pub type FocusId = u32;
pub struct FocusManager  // Debug, Clone, Default
impl FocusManager {
    pub fn new() -> Self;
    /// Registers an element or updates its rectangle; the order of first registration is the Tab order.
    pub fn register(&mut self, id: FocusId, bounds: UiRect, corner_radius: f32);
    pub fn unregister(&mut self, id: FocusId);
    pub fn focused(&self) -> Option<FocusId>;
    pub fn focus(&mut self, id: FocusId) -> bool;       // by program: keeps the ring's visibility
    pub fn blur(&mut self);
    /// Tab, Shift+Tab. Returns the newly focused element when the key was used.
    pub fn on_key(&mut self, modifiers: Modifiers, key: KeyCode) -> Option<FocusId>;
    /// Moves to the nearest element in the direction of an arrow key.
    pub fn move_towards(&mut self, key: KeyCode) -> Option<FocusId>;
    /// A press focuses the topmost (last registered) element under the point and hides the ring.
    pub fn on_pointer(&mut self, event: PointerEvent) -> Option<FocusId>;
    pub fn push_trap(&mut self, members: &[FocusId]);   // focuses the first registered member
    pub fn pop_trap(&mut self);                         // restores the focus from before
    pub fn step(&mut self, dt_secs: f32) -> bool;
    pub fn ring_lens(&self) -> Option<LensSpec>;
}
```
## Behaviour
- Tab without focus goes to the first element, Shift+Tab to the last; both wrap. Tab with Ctrl, Alt or Meta is not used. Nothing registered: None.
- Unregistering the focused element clears the focus; the next Tab continues at its place in the order.
- move_towards: candidates have their centre in the 90 degree cone of the direction from the current centre; the nearest by distance along the direction plus twice the sideways distance wins, ties by order. No candidate: focus stays, None. Without focus it acts like Tab.
- A press outside every element clears the focus. Move, Up and Leave do nothing.
- Traps nest. While one is active only its members can be focused in any way; a press outside them hides the ring and leaves the focus as it is. Members may be registered later. pop_trap without a trap does nothing; an earlier element that is gone means no focus.
- Ring: 3 px outside the element's bounds, radius + 3, refraction_boost 1.6, rim_boost 2.0, no tint. Rectangle by SpringRect (omega 26), opacity by Spring1D (omega 26). It becomes visible by Tab and move_towards. Appearing from invisible it starts at the element, without gliding in from the last place. When the bounds of the focused element change it follows. None when fully invisible.
- Non-finite bounds count as 0; output is always finite.

Check: `cargo test -p vitrum --test selfcheck_focus` and `cargo test -p vitrum --lib focus::`.
Expected size: about 200 lines plus tests.
