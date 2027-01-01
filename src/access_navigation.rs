//! What screen readers are told about navigation and toolbars.
//!
//! Each takes the role of its pattern in the ARIA Authoring Practices, or of
//! the nearest one. A part is clicked to choose it; only the control as a whole
//! takes the focus.

use accesskit::{Action, AriaCurrent, Node, Role};

use crate::access::Accessible;
use crate::components::breadcrumb::GlassBreadcrumb;
use crate::components::carousel::GlassCarousel;
use crate::components::command_bar::GlassCommandBar;
use crate::components::dock::GlassDock;
use crate::components::floating_toolbar::GlassFloatingToolbar;
use crate::components::navbar::GlassNavbar;
use crate::components::sidebar::{GlassSidebar, SidebarMode};
use crate::components::status_bar::GlassStatusBar;
use crate::components::tree_row::GlassTreeRow;
use crate::components::window_chrome::GlassTitleBar;

fn named(role: Role, label: &str, actions: &[Action]) -> Node {
    let mut node = Node::new(role);
    node.set_label(label);
    for &action in actions {
        node.add_action(action);
    }
    node
}

/// A control with `size` parts.
fn group(role: Role, label: &str, size: usize, actions: &[Action]) -> Node {
    let mut node = named(role, label, actions);
    node.set_size_of_set(size);
    node
}

/// Part `index` of a control with `size` parts; `None` past its end.
fn part(role: Role, label: &str, index: usize, size: usize) -> Option<Node> {
    // Windows counts the position from 1 in an `i32`.
    (index < size.min(i32::MAX as usize)).then(|| {
        let mut node = named(role, label, &[Action::Click]);
        node.set_position_in_set(index);
        node.set_size_of_set(size);
        node
    })
}

/// Adds that the node is open or closed, and the action that changes it.
fn set_open(node: &mut Node, open: bool) {
    node.set_expanded(open);
    node.add_action(if open {
        Action::Collapse
    } else {
        Action::Expand
    });
}

/// Its entries belong to the app. A hidden sidebar offers nothing.
impl Accessible for GlassSidebar {
    fn access_node(&self, label: &str) -> Node {
        if self.mode() == SidebarMode::Hidden {
            let mut node = named(Role::Navigation, label, &[]);
            node.set_hidden();
            return node;
        }
        let mut node = named(Role::Navigation, label, &[Action::Click, Action::Focus]);
        // Only the pointer holds a rail open: no key or mode change would close it.
        if self.is_hover_expanded() {
            node.set_expanded(true);
        } else {
            set_open(&mut node, self.mode() == SidebarMode::Expanded);
        }
        node
    }
}

impl Accessible for GlassNavbar {
    fn access_node(&self, label: &str) -> Node {
        group(Role::Navigation, label, self.count(), &[Action::Focus])
    }

    fn access_item(&self, index: usize, label: &str) -> Option<Node> {
        let mut node = part(Role::Button, label, index, self.count())?;
        if index == self.active() {
            node.set_aria_current(AriaCurrent::Page);
        }
        Some(node)
    }
}

/// The last link is the page shown.
impl Accessible for GlassBreadcrumb {
    fn access_node(&self, label: &str) -> Node {
        group(Role::Navigation, label, self.count(), &[Action::Focus])
    }

    fn access_item(&self, index: usize, label: &str) -> Option<Node> {
        let mut node = part(Role::Link, label, index, self.count())?;
        if index + 1 == self.count() {
            node.set_aria_current(AriaCurrent::Page);
        }
        Some(node)
    }
}

/// The highlighted command is marked current, not selected: Windows sends no
/// click for an option that is selected already, so it could not be run.
impl Accessible for GlassCommandBar {
    fn access_node(&self, label: &str) -> Node {
        let mut node = group(Role::ListBox, label, self.count(), &[]);
        if self.is_open() {
            node.add_action(Action::Focus);
        } else {
            node.set_hidden();
        }
        node
    }

    fn access_item(&self, index: usize, label: &str) -> Option<Node> {
        let mut node = part(Role::ListBoxOption, label, index, self.count())?;
        if !self.is_open() {
            node.remove_action(Action::Click);
            node.set_hidden();
        }
        if index == self.selected() {
            node.set_aria_current(AriaCurrent::True);
        }
        Some(node)
    }
}

/// It takes no keys; the app selects the tool that is clicked.
impl Accessible for GlassFloatingToolbar {
    fn access_node(&self, label: &str) -> Node {
        group(Role::Toolbar, label, self.count(), &[])
    }

    fn access_item(&self, index: usize, label: &str) -> Option<Node> {
        let mut node = part(Role::Button, label, index, self.count())?;
        if index == self.active() {
            node.set_aria_current(AriaCurrent::True);
        }
        Some(node)
    }
}

impl Accessible for GlassDock {
    fn access_node(&self, label: &str) -> Node {
        let size = self.item_scales().len();
        group(Role::Toolbar, label, size, &[Action::Focus])
    }

    fn access_item(&self, index: usize, label: &str) -> Option<Node> {
        part(Role::Button, label, index, self.item_scales().len())
    }
}

/// One tab for each page.
impl Accessible for GlassCarousel {
    fn access_node(&self, label: &str) -> Node {
        group(Role::Group, label, self.page_count(), &[Action::Focus])
    }

    fn access_item(&self, index: usize, label: &str) -> Option<Node> {
        let mut node = part(Role::Tab, label, index, self.page_count())?;
        node.set_selected(index == self.state().0);
        Some(node)
    }
}

impl Accessible for GlassTreeRow {
    fn access_node(&self, label: &str) -> Node {
        let mut node = named(Role::TreeItem, label, &[Action::Click, Action::Focus]);
        // Counted from 0; the Windows adapter adds 1.
        node.set_level(self.depth());
        node.set_selected(self.is_selected());
        set_open(&mut node, self.is_expanded());
        node
    }
}

impl Accessible for GlassStatusBar {
    fn access_node(&self, label: &str) -> Node {
        group(Role::Toolbar, label, self.count(), &[Action::Focus])
    }

    fn access_item(&self, index: usize, label: &str) -> Option<Node> {
        part(Role::Button, label, index, self.count())
    }
}

/// The parts are minimize, maximize and close. It takes no keys.
impl Accessible for GlassTitleBar {
    fn access_node(&self, label: &str) -> Node {
        group(Role::TitleBar, label, 3, &[])
    }

    fn access_item(&self, index: usize, label: &str) -> Option<Node> {
        part(Role::Button, label, index, 3)
    }
}
