//! What screen readers are told about the controls made of several parts and
//! the text fields.
//!
//! Each takes the role of its pattern in the ARIA Authoring Practices, or of
//! the nearest one. Only what reaches a Windows pattern is offered.

use accesskit::{Action, HasPopup, Node, Role, SortDirection, Toggled};

use crate::access::Accessible;
use crate::components::code_input::GlassCodeInput;
use crate::components::combobox::GlassCombobox;
use crate::components::menu::{GlassMenu, MenuItem};
use crate::components::menubar::GlassMenuBar;
use crate::components::pill_input::GlassPillInput;
use crate::components::scroll_area::GlassScrollArea;
use crate::components::spinner::GlassSpinner;
use crate::components::table::GlassTable;
use crate::components::text_area::GlassTextArea;
use crate::components::toggle_group::GlassToggleGroup;

fn named(role: Role, label: &str, actions: &[Action]) -> Node {
    let mut node = Node::new(role);
    node.set_label(label);
    for &action in actions {
        node.add_action(action);
    }
    node
}

/// A group of `size` parts that takes keys.
fn group(role: Role, label: &str, size: usize) -> Node {
    let mut node = named(role, label, &[Action::Focus]);
    node.set_size_of_set(size);
    node
}

/// Part `index` of `size`; `None` past the end.
fn part(role: Role, label: &str, index: usize, size: usize, actions: &[Action]) -> Option<Node> {
    // Windows counts the position from 1 in an `i32`.
    (index < size.min(i32::MAX as usize)).then(|| {
        let mut node = named(role, label, actions);
        node.set_position_in_set(index);
        node.set_size_of_set(size);
        node
    })
}

/// Adds the state of something that opens, and the action that turns it.
fn expandable(node: &mut Node, open: bool) {
    node.set_expanded(open);
    node.add_action(if open {
        Action::Collapse
    } else {
        Action::Expand
    });
}

/// A text box the app can also fill.
fn text_field(role: Role, label: &str, text: &str) -> Node {
    let mut node = named(role, label, &[Action::Focus, Action::SetValue]);
    node.set_value(text);
    node
}

/// One password field for each box. The code is a secret, so no node has a
/// value.
impl Accessible for GlassCodeInput {
    fn access_node(&self, label: &str) -> Node {
        // One lens for each box.
        group(Role::Group, label, self.lenses().len())
    }

    // No `Click`: Windows has no way to click a text field.
    fn access_item(&self, index: usize, label: &str) -> Option<Node> {
        part(Role::PasswordInput, label, index, self.lenses().len(), &[])
    }
}

/// The parts are the options in the order of [`GlassCombobox::matches`], hidden
/// while the list is closed. The highlighted one is selected.
impl Accessible for GlassCombobox {
    fn access_node(&self, label: &str) -> Node {
        let mut node = text_field(Role::EditableComboBox, label, self.edit().text());
        node.add_action(Action::Click);
        node.set_size_of_set(self.matches().len());
        expandable(&mut node, self.is_open());
        node
    }

    fn access_item(&self, index: usize, label: &str) -> Option<Node> {
        let size = self.matches().len();
        let mut node = part(Role::ListBoxOption, label, index, size, &[])?;
        node.set_selected(self.highlighted() == Some(index));
        if self.is_open() {
            node.add_action(Action::Click);
        } else {
            node.set_hidden();
        }
        Some(node)
    }
}

/// The items of the deepest open panel, the one that the keys move in.
fn shown(menu: &GlassMenu) -> &[MenuItem] {
    menu.panels().last().map_or(&[], |panel| panel.items)
}

// shortcut: each menu node counts its whole panel; keep the count in `GlassMenu`
// if menus grow long.
fn entries(items: &[MenuItem]) -> usize {
    items.iter().filter(|&i| *i != MenuItem::Separator).count()
}

/// Hidden while closed. The parts are the items of the deepest open panel, by
/// their index in [`MenuPanel::items`](crate::components::menu::MenuPanel); a
/// separator is no part.
impl Accessible for GlassMenu {
    fn access_node(&self, label: &str) -> Node {
        let mut node = group(Role::Menu, label, entries(shown(self)));
        if !self.is_open() {
            node.remove_action(Action::Focus);
            node.set_hidden();
        }
        node
    }

    fn access_item(&self, index: usize, label: &str) -> Option<Node> {
        let items = shown(self);
        let (role, enabled) = match items.get(index)? {
            MenuItem::Action { enabled, .. } | MenuItem::Submenu { enabled, .. } => {
                (Role::MenuItem, *enabled)
            }
            MenuItem::Check { enabled, .. } => (Role::MenuItemCheckBox, *enabled),
            MenuItem::Separator => return None,
        };
        let position = entries(&items[..index]);
        let mut node = part(role, label, position, entries(items), &[])?;
        match &items[index] {
            MenuItem::Check { on, .. } => node.set_toggled(Toggled::from(*on)),
            MenuItem::Submenu { .. } => node.set_has_popup(HasPopup::Menu),
            _ => {}
        }
        if !enabled {
            node.set_disabled();
            return Some(node);
        }
        node.add_action(Action::Click);
        // The deepest panel has no open submenu.
        if matches!(items[index], MenuItem::Submenu { .. }) {
            expandable(&mut node, false);
        }
        Some(node)
    }
}

/// The parts are the titles. The app describes the open menu too, as a control
/// with an id of its own: [`GlassMenuBar::open_menu`] gives it, and
/// [`GlassMenu`] is [`Accessible`].
impl Accessible for GlassMenuBar {
    fn access_node(&self, label: &str) -> Node {
        group(Role::MenuBar, label, self.count())
    }

    fn access_item(&self, index: usize, label: &str) -> Option<Node> {
        let mut node = part(Role::MenuItem, label, index, self.count(), &[Action::Click])?;
        node.set_has_popup(HasPopup::Menu);
        expandable(&mut node, self.open_index() == Some(index));
        Some(node)
    }
}

/// Parts `0..columns()` are the column headers, with the sort direction; row
/// `r` is part `columns() + r`.
impl Accessible for GlassTable {
    fn access_node(&self, label: &str) -> Node {
        let mut node = named(Role::Grid, label, &[Action::Focus]);
        node.set_multiselectable();
        node
    }

    fn access_item(&self, index: usize, label: &str) -> Option<Node> {
        let columns = self.columns();
        if index < columns {
            let mut node = part(Role::ColumnHeader, label, index, columns, &[Action::Click])?;
            if let Some((_, ascending)) = self.sort().filter(|&(column, _)| column == index) {
                node.set_sort_direction(if ascending {
                    SortDirection::Ascending
                } else {
                    SortDirection::Descending
                });
            }
            return Some(node);
        }
        let row = index - columns;
        // Windows shows the selection of a list item, not of a row.
        let mut node = part(Role::ListItem, label, row, self.rows(), &[Action::Click])?;
        node.set_selected(self.selected().contains(&row));
        Some(node)
    }
}

/// One toggle button for each option.
impl Accessible for GlassToggleGroup {
    fn access_node(&self, label: &str) -> Node {
        group(Role::Group, label, self.count())
    }

    fn access_item(&self, index: usize, label: &str) -> Option<Node> {
        let mut node = part(Role::Button, label, index, self.count(), &[Action::Click])?;
        node.set_toggled(Toggled::from(self.is_on(index)));
        Some(node)
    }
}

impl Accessible for GlassTextArea {
    fn access_node(&self, label: &str) -> Node {
        text_field(Role::MultilineTextInput, label, self.edit().text())
    }
}

impl Accessible for GlassPillInput {
    fn access_node(&self, label: &str) -> Node {
        text_field(Role::TextInput, label, self.text())
    }
}

/// No scroll position: the control does not tell how long its content is.
impl Accessible for GlassScrollArea {
    fn access_node(&self, label: &str) -> Node {
        named(Role::ScrollView, label, &[Action::Focus])
    }
}

/// Progress without a value, hidden while inactive.
impl Accessible for GlassSpinner {
    fn access_node(&self, label: &str) -> Node {
        let mut node = named(Role::ProgressIndicator, label, &[]);
        if !self.is_active() {
            node.set_hidden();
        }
        node
    }
}
