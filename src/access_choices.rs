//! What screen readers are told about the controls with a choice.
//!
//! Each takes the role of its pattern in the ARIA Authoring Practices, or of
//! the nearest one. A part is clicked to choose it; only the control as a whole
//! takes the focus.

use accesskit::{Action, AriaCurrent, Node, Role, Toggled};

use crate::access::Accessible;
use crate::components::calendar_pill::GlassCalendarPill;
use crate::components::checkbox::GlassCheckbox;
use crate::components::chip::GlassChipGroup;
use crate::components::color_swatch::GlassColorSwatch;
use crate::components::pagination::GlassPagination;
use crate::components::radio_group::GlassRadioGroup;
use crate::components::select::GlassSelect;
use crate::components::sheet_tabs::GlassSheetTabs;
use crate::components::switch::GlassSwitch;
use crate::components::tab_strip::GlassTabStrip;
use crate::components::tabs::GlassSegmentedTabs;
use crate::components::tag_input::GlassTagInput;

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

/// Part `index` of a group of `size`; `None` past its end.
fn part(role: Role, label: &str, index: usize, size: usize) -> Option<Node> {
    // Windows counts the position from 1 in an `i32`.
    (index < size.min(i32::MAX as usize)).then(|| {
        let mut node = named(role, label, &[Action::Click]);
        node.set_position_in_set(index);
        node.set_size_of_set(size);
        node
    })
}

fn radio(label: &str, index: usize, size: usize, on: bool) -> Option<Node> {
    let mut node = part(Role::RadioButton, label, index, size)?;
    node.set_toggled(Toggled::from(on));
    Some(node)
}

fn tab(label: &str, index: usize, size: usize, on: bool) -> Option<Node> {
    let mut node = part(Role::Tab, label, index, size)?;
    node.set_selected(on);
    Some(node)
}

/// A control that is on or off and has no parts.
fn toggle(role: Role, label: &str, on: bool, actions: &[Action]) -> Node {
    let mut node = named(role, label, actions);
    node.set_toggled(Toggled::from(on));
    node
}

impl Accessible for GlassCheckbox {
    fn access_node(&self, label: &str) -> Node {
        let actions = [Action::Click, Action::Focus];
        toggle(Role::CheckBox, label, self.is_checked(), &actions)
    }
}

/// With more than two options it is a group of radio buttons.
impl Accessible for GlassSwitch {
    fn access_node(&self, label: &str) -> Node {
        if self.option_count() > 2 {
            return group(Role::RadioGroup, label, self.option_count());
        }
        let actions = [Action::Click, Action::Focus];
        toggle(Role::Switch, label, self.is_checked(), &actions)
    }

    fn access_item(&self, index: usize, label: &str) -> Option<Node> {
        let size = self.option_count();
        (size > 2).then(|| radio(label, index, size, index == self.selected()))?
    }
}

impl Accessible for GlassRadioGroup {
    fn access_node(&self, label: &str) -> Node {
        group(Role::RadioGroup, label, self.count())
    }

    fn access_item(&self, index: usize, label: &str) -> Option<Node> {
        radio(label, index, self.count(), index == self.selected())
    }
}

impl Accessible for GlassSegmentedTabs {
    fn access_node(&self, label: &str) -> Node {
        group(Role::TabList, label, self.tab_count())
    }

    fn access_item(&self, index: usize, label: &str) -> Option<Node> {
        tab(label, index, self.tab_count(), index == self.selected())
    }
}

impl Accessible for GlassTabStrip {
    fn access_node(&self, label: &str) -> Node {
        group(Role::TabList, label, self.state().0)
    }

    fn access_item(&self, index: usize, label: &str) -> Option<Node> {
        let (size, active) = self.state();
        tab(label, index, size, index == active)
    }
}

impl Accessible for GlassSheetTabs {
    fn access_node(&self, label: &str) -> Node {
        group(Role::TabList, label, self.count())
    }

    fn access_item(&self, index: usize, label: &str) -> Option<Node> {
        tab(label, index, self.count(), index == self.active())
    }
}

/// Radio buttons when one chip at most is selected, else toggle buttons.
impl Accessible for GlassChipGroup {
    fn access_node(&self, label: &str) -> Node {
        let role = if self.multi_select() {
            Role::Group
        } else {
            Role::RadioGroup
        };
        group(role, label, self.count())
    }

    fn access_item(&self, index: usize, label: &str) -> Option<Node> {
        let on = self.is_selected(index)?;
        if !self.multi_select() {
            return radio(label, index, self.count(), on);
        }
        let mut node = part(Role::Button, label, index, self.count())?;
        node.set_toggled(Toggled::from(on));
        Some(node)
    }
}

/// The options are there while the list is closed too. Windows opens and closes
/// it with `Expand` and `Collapse`, not with `Click`.
impl Accessible for GlassSelect {
    fn access_node(&self, label: &str) -> Node {
        let mut node = group(Role::ComboBox, label, self.options().len());
        node.add_action(Action::Click);
        node.set_value(self.selected_label());
        node.set_expanded(self.is_open());
        node.add_action(if self.is_open() {
            Action::Collapse
        } else {
            Action::Expand
        });
        node
    }

    fn access_item(&self, index: usize, label: &str) -> Option<Node> {
        let mut node = part(Role::ListBoxOption, label, index, self.options().len())?;
        node.set_selected(index == self.selected());
        Some(node)
    }
}

impl Accessible for GlassColorSwatch {
    fn access_node(&self, label: &str) -> Node {
        group(Role::RadioGroup, label, self.count())
    }

    fn access_item(&self, index: usize, label: &str) -> Option<Node> {
        radio(label, index, self.count(), index == self.selected().0)
    }
}

/// One button for each page; the pages in view are marked current. A selected
/// state would leave Windows no way to press them.
impl Accessible for GlassPagination {
    fn access_node(&self, label: &str) -> Node {
        group(Role::Navigation, label, self.pages())
    }

    fn access_item(&self, index: usize, label: &str) -> Option<Node> {
        let mut node = part(Role::Button, label, index, self.pages())?;
        let first = self.current();
        if index >= first && index - first < self.visible_span() {
            node.set_aria_current(AriaCurrent::Page);
        }
        Some(node)
    }
}

/// It takes no keys, and a tag cannot be chosen.
impl Accessible for GlassTagInput {
    fn access_node(&self, label: &str) -> Node {
        let mut node = named(Role::List, label, &[]);
        node.set_size_of_set(self.tags().len());
        node
    }

    fn access_item(&self, index: usize, label: &str) -> Option<Node> {
        let mut node = part(Role::ListItem, label, index, self.tags().len())?;
        node.remove_action(Action::Click);
        Some(node)
    }
}

/// It takes no keys; the app toggles it.
impl Accessible for GlassCalendarPill {
    fn access_node(&self, label: &str) -> Node {
        toggle(Role::Button, label, self.state().2, &[Action::Click])
    }
}
