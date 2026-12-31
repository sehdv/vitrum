Goal: Offer the controls of a window to Windows screen readers
Owns: src/access_window.rs, tests/selfcheck_access_window.rs
Worktree: C:\Users\vsehd\GitHub\vitrum-wt\feat-accessibility
Read first: openspec/changes/accessibility/design.md, the files under specs/, and src/access.rs.
Do not touch: committed selfcheck_ tests, other production files. In src/lib.rs, Cargo.toml and ci.yml add only the lines your unit needs.
Stop rule: report a wrong or unclear spec instead of guessing.
Files below src/ use .expect(..), never .unwrap(), tests too (node scripts/lint-quality.mjs).

## Facts
- accesskit_windows 0.35.3 has SubclassingAdapter. new() must run on the window's thread before the window is first shown, else it panics. update_if_active gives QueuedEvents that must be raise()d. Read the crate's source in the cargo registry for the exact signatures and for the version of the windows crate it uses.

## Produces
- `AccessWindow::new(hwnd: Hwnd, tree: &AccessTree, on_action: impl FnMut(AccessAction) + Send + 'static) -> Result<Self, AccessError>`
- `AccessAction { control: Option<FocusId>, request: accesskit::ActionRequest }`: control is None for the window itself.
- `AccessWindow::update(&mut self, tree: &AccessTree, focused: Option<FocusId>)`
- `AccessError`: NotAWindow, WrongThread, AlreadyVisible; an Error with a clear sentence each.

## Behaviour
- Every reason for which AccessKit would panic gives an AccessError first: a window that does not exist, one of another thread, one already shown.
- The first request of a client gets the last tree given to new or update, not an empty one.
- update raises the events. Without a client it costs next to nothing: the tree is not copied when no client listens, as far as AccessKit allows; keep only what the activation handler needs.
- Drop before or after the window is destroyed does not panic.
- The handler runs where AccessKit calls it; say in the doc comment which thread that is.

## Tests the lead insists on
- Real windows made by the test (hidden, shown, destroyed, of another thread).
- A UI Automation client in the test (IUIAutomation from the windows crate, ElementFromHandle on another thread while the window's thread pumps messages) finds a slider and a button with name, role and rectangle, and Invoke on the button reaches the handler with its id. If that needs features of the windows crate, add them as dev features only.

Check: `cargo test -p vitrum --test selfcheck_access_window`
Expected size: about 130 lines plus tests
