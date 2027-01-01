//! What screen readers are told about the overlays and live regions.
//!
//! Each takes the role of its pattern in the ARIA Authoring Practices, or of
//! the nearest one. A closed overlay is hidden and offers no actions.

use accesskit::{Action, Live, Node, Role};

use crate::access::Accessible;
use crate::components::action_sheet::GlassActionSheet;
use crate::components::alert_banner::{AlertSeverity, GlassAlertBanner};
use crate::components::bottom_sheet::GlassBottomSheet;
use crate::components::context_bar::GlassContextBar;
use crate::components::drawer::GlassDrawer;
use crate::components::modal::GlassModal;
use crate::components::notification_stack::GlassNotificationStack;
use crate::components::popover::GlassPopover;
use crate::components::radial_menu::GlassRadialMenu;
use crate::components::spotlight::GlassSpotlight;
use crate::components::toast::{GlassToast, ToastState};
use crate::components::tooltip::GlassTooltip;

/// A node that is there only while `shown`.
fn overlay(role: Role, label: &str, shown: bool, actions: &[Action]) -> Node {
    let mut node = Node::new(role);
    node.set_label(label);
    if shown {
        for &action in actions {
            node.add_action(action);
        }
    } else {
        node.set_hidden();
    }
    node
}

/// Part `index` of an overlay with `size` parts that are clicked; `None` past
/// its end. The tree is flat, so each part is hidden on its own.
fn part(role: Role, label: &str, index: usize, size: usize, shown: bool) -> Option<Node> {
    // Windows counts the position from 1 in an `i32`.
    (index < size.min(i32::MAX as usize)).then(|| {
        let mut node = overlay(role, label, shown, &[Action::Click]);
        node.set_position_in_set(index);
        node.set_size_of_set(size);
        node
    })
}

/// A node for `size` parts.
fn set(role: Role, label: &str, size: usize, shown: bool, actions: &[Action]) -> Node {
    let mut node = overlay(role, label, shown, actions);
    node.set_size_of_set(size);
    node
}

/// A live region, read out when it changes.
fn live(role: Role, label: &str, shown: bool, urgency: Live) -> Node {
    let mut node = overlay(role, label, shown, &[]);
    node.set_live(urgency);
    node
}

/// The only overlay that is modal. The app keeps the focus inside it with
/// [`FocusManager::push_trap`](crate::FocusManager::push_trap).
impl Accessible for GlassModal {
    fn access_node(&self, label: &str) -> Node {
        let mut node = overlay(Role::Dialog, label, self.is_open(), &[Action::Focus]);
        if self.is_open() {
            node.set_modal();
        }
        node
    }
}

impl Accessible for GlassDrawer {
    fn access_node(&self, label: &str) -> Node {
        overlay(Role::Dialog, label, self.is_open(), &[Action::Focus])
    }
}

/// It takes no keys; the app toggles it.
impl Accessible for GlassBottomSheet {
    fn access_node(&self, label: &str) -> Node {
        overlay(Role::Dialog, label, self.is_open(), &[])
    }
}

/// Its value is the query. It takes no keys; the app types into it.
impl Accessible for GlassSpotlight {
    fn access_node(&self, label: &str) -> Node {
        let mut node = overlay(Role::Dialog, label, self.is_open(), &[]);
        node.set_value(self.query());
        node
    }
}

/// It takes no keys or pointer; the app runs the action that is clicked.
impl Accessible for GlassActionSheet {
    fn access_node(&self, label: &str) -> Node {
        let size = self.actions().len();
        set(Role::Menu, label, size, self.is_open(), &[])
    }

    fn access_item(&self, index: usize, label: &str) -> Option<Node> {
        let size = self.actions().len();
        part(Role::MenuItem, label, index, size, self.is_open())
    }
}

/// Warnings and errors interrupt; the rest waits its turn.
impl Accessible for GlassAlertBanner {
    fn access_node(&self, label: &str) -> Node {
        let (severity, dismissed) = self.state();
        let (role, urgency) = match severity {
            AlertSeverity::Info | AlertSeverity::Success => (Role::Status, Live::Polite),
            AlertSeverity::Warning | AlertSeverity::Error => (Role::Alert, Live::Assertive),
        };
        live(role, label, !dismissed, urgency)
    }
}

impl Accessible for GlassToast {
    fn access_node(&self, label: &str) -> Node {
        let shown = self.state() != ToastState::Hidden;
        live(Role::Status, label, shown, Live::Polite)
    }
}

impl Accessible for GlassPopover {
    fn access_node(&self, label: &str) -> Node {
        let open = self.is_open();
        set(Role::Menu, label, self.count(), open, &[Action::Focus])
    }

    fn access_item(&self, index: usize, label: &str) -> Option<Node> {
        part(Role::MenuItem, label, index, self.count(), self.is_open())
    }
}

impl Accessible for GlassRadialMenu {
    fn access_node(&self, label: &str) -> Node {
        let open = self.is_open();
        set(Role::Menu, label, self.count(), open, &[Action::Focus])
    }

    fn access_item(&self, index: usize, label: &str) -> Option<Node> {
        part(Role::MenuItem, label, index, self.count(), self.is_open())
    }
}

impl Accessible for GlassContextBar {
    fn access_node(&self, label: &str) -> Node {
        let shown = self.is_visible();
        set(Role::Toolbar, label, self.count(), shown, &[Action::Focus])
    }

    fn access_item(&self, index: usize, label: &str) -> Option<Node> {
        part(Role::Button, label, index, self.count(), self.is_visible())
    }
}

/// It takes no keys or pointer; the app shows and hides it.
impl Accessible for GlassTooltip {
    fn access_node(&self, label: &str) -> Node {
        overlay(Role::Tooltip, label, self.is_visible(), &[])
    }
}

/// A click on a card dismisses it. Cards that fade out are left out, so part
/// `index` is the card `ids().nth(index)`.
impl Accessible for GlassNotificationStack {
    fn access_node(&self, label: &str) -> Node {
        let mut node = live(Role::List, label, true, Live::Polite);
        node.add_action(Action::Focus);
        node.set_size_of_set(self.ids().count());
        node
    }

    fn access_item(&self, index: usize, label: &str) -> Option<Node> {
        let mut node = part(Role::ListItem, label, index, self.ids().count(), true)?;
        // The tree is flat: a card must be live itself to be read out on arrival.
        node.set_live(Live::Polite);
        Some(node)
    }
}
