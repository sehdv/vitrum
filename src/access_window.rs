//! Offers the accessibility nodes of a window to Windows screen readers.

use std::cell::RefCell;
use std::error::Error;
use std::fmt;
use std::rc::Rc;

use accesskit::{ActionHandler, ActionRequest, ActivationHandler, TreeUpdate};
use accesskit_windows::SubclassingAdapter;
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::WindowsAndMessaging::{
    GetPropW, GetWindowThreadProcessId, IsWindow, IsWindowVisible,
};
use windows::core::w;

use crate::access::AccessTree;
use crate::focus::FocusId;
use crate::types::Hwnd;

/// An action that assistive technology asks of the app.
#[derive(Debug, Clone, PartialEq)]
pub struct AccessAction {
    /// The control it is meant for; `None` for the window itself.
    pub control: Option<FocusId>,
    /// What to do, as AccessKit gives it.
    pub request: ActionRequest,
}

/// Why a window cannot offer its controls.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccessError {
    /// The handle names no window.
    NotAWindow,
    /// The window belongs to another thread.
    WrongThread,
    /// The window has been shown already.
    AlreadyVisible,
    /// The window already has an AccessKit adapter.
    AlreadyAttached,
}

impl fmt::Display for AccessError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NotAWindow => "the handle does not name a window",
            Self::WrongThread => "the window belongs to another thread",
            Self::AlreadyVisible => "the window is already visible; attach before showing it",
            Self::AlreadyAttached => "the window already has an accessibility adapter",
        })
    }
}

impl Error for AccessError {}

/// The tree for the first client; `None` once a client has it.
type Waiting = Rc<RefCell<Option<(AccessTree, Option<FocusId>)>>>;

struct Activation(Waiting);

impl ActivationHandler for Activation {
    fn request_initial_tree(&mut self) -> Option<TreeUpdate> {
        let (tree, focused) = self.0.borrow_mut().take()?;
        Some(tree.update(focused))
    }
}

struct Actions<F>(F);

impl<F: FnMut(AccessAction)> ActionHandler for Actions<F> {
    fn do_action(&mut self, request: ActionRequest) {
        (self.0)(AccessAction {
            control: AccessTree::focus_id(request.target_node),
            request,
        });
    }
}

/// The controls of one window, as UI Automation sees them.
pub struct AccessWindow {
    hwnd: HWND,
    adapter: SubclassingAdapter,
    waiting: Waiting,
}

impl AccessWindow {
    /// Offers `tree` for the window `hwnd`. Call this on the window's thread,
    /// before the window is first shown or given the focus. The bounds in the
    /// tree are relative to the window's client area.
    ///
    /// `on_action` runs on the thread UI Automation calls on, which may or may
    /// not be the window's thread, so hand the work over to the thread that
    /// owns the controls.
    ///
    /// # Errors
    ///
    /// See [`AccessError`].
    pub fn new(
        hwnd: Hwnd,
        tree: &AccessTree,
        on_action: impl FnMut(AccessAction) + Send + 'static,
    ) -> Result<Self, AccessError> {
        let hwnd = HWND(hwnd.0 as *mut _);
        // AccessKit panics on each of these.
        // SAFETY: these functions accept any handle value.
        unsafe {
            if !IsWindow(Some(hwnd)).as_bool() {
                return Err(AccessError::NotAWindow);
            }
            if GetWindowThreadProcessId(hwnd, None) != GetCurrentThreadId() {
                return Err(AccessError::WrongThread);
            }
            if IsWindowVisible(hwnd).as_bool() {
                return Err(AccessError::AlreadyVisible);
            }
            // The name accesskit_windows marks its windows with.
            if !GetPropW(hwnd, w!("AccessKitAdapter")).is_invalid() {
                return Err(AccessError::AlreadyAttached);
            }
        }
        let waiting: Waiting = Rc::new(RefCell::new(Some((tree.clone(), None))));
        let adapter =
            SubclassingAdapter::new(hwnd, Activation(waiting.clone()), Actions(on_action));
        Ok(Self {
            hwnd,
            adapter,
            waiting,
        })
    }

    /// Replaces the tree and its focus, and tells connected clients what
    /// changed. Does nothing once the window is destroyed.
    pub fn update(&mut self, tree: &AccessTree, focused: Option<FocusId>) {
        // AccessKit panics if UI Automation refuses an event, so raise none for
        // a destroyed window.
        // SAFETY: IsWindow accepts any handle value.
        if !unsafe { IsWindow(Some(self.hwnd)) }.as_bool() {
            return;
        }
        if let Some(waiting) = self.waiting.borrow_mut().as_mut() {
            *waiting = (tree.clone(), focused);
            return;
        }
        if let Some(events) = self.adapter.update_if_active(|| tree.update(focused)) {
            events.raise();
        }
    }
}
