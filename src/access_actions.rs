//! What screen readers are told about buttons, menus and cards.
//!
//! Each takes the role of its pattern in the ARIA Authoring Practices, or of
//! the nearest one. None of these buttons carries a selected state, which would
//! leave Windows no way to press it.

use accesskit::{Action, HasPopup, Node, Role, Toggled};

use crate::access::Accessible;
use crate::components::accordion::GlassAccordion;
use crate::components::avatar_ring::{GlassAvatarRing, PresenceState};
use crate::components::button::GlassButton;
use crate::components::fab::GlassFab;
use crate::components::media_card::GlassMediaCard;
use crate::components::mini_player::GlassMiniPlayer;
use crate::components::search_pill::GlassSearchPill;
use crate::components::slider::GlassSlider;
use crate::components::{UiRect, finite_or};

fn named(role: Role, label: &str, actions: &[Action]) -> Node {
    let mut node = Node::new(role);
    node.set_label(label);
    for &action in actions {
        node.add_action(action);
    }
    node
}

/// Says whether `node` is open, and offers to change that.
fn expandable(mut node: Node, open: bool) -> Node {
    node.set_expanded(open);
    node.add_action(if open {
        Action::Collapse
    } else {
        Action::Expand
    });
    node
}

/// Part `index` of a group of `size`.
fn part(role: Role, label: &str, index: usize, size: usize) -> Node {
    let mut node = named(role, label, &[Action::Click]);
    node.set_position_in_set(index);
    node.set_size_of_set(size);
    node
}

/// The play button of a player.
fn play(label: &str, playing: bool) -> Node {
    let mut node = part(Role::Button, label, 0, 2);
    node.set_toggled(Toggled::from(playing));
    node
}

impl Accessible for GlassButton {
    fn access_node(&self, label: &str) -> Node {
        named(Role::Button, label, &[Action::Click, Action::Focus])
    }
}

/// A menu button. The items of a closed menu are hidden.
impl Accessible for GlassFab {
    fn access_node(&self, label: &str) -> Node {
        let mut node = named(Role::Button, label, &[Action::Click, Action::Focus]);
        node.set_has_popup(HasPopup::Menu);
        expandable(node, self.is_expanded())
    }

    fn access_item(&self, index: usize, label: &str) -> Option<Node> {
        let size = self.action_count();
        (index < size).then(|| {
            let mut node = part(Role::MenuItem, label, index, size);
            if !self.is_expanded() {
                node.remove_action(Action::Click);
                node.set_hidden();
            }
            node
        })
    }
}

/// A disclosure button. A `Click` while it is open changes nothing; `Collapse`
/// closes it.
impl Accessible for GlassSearchPill {
    fn access_node(&self, label: &str) -> Node {
        let node = named(Role::Button, label, &[Action::Click, Action::Focus]);
        expandable(node, self.is_expanded())
    }
}

/// A group with one button for each section header.
impl Accessible for GlassAccordion {
    fn access_node(&self, label: &str) -> Node {
        let mut node = named(Role::Group, label, &[Action::Focus]);
        node.set_size_of_set(self.section_rects().len());
        node
    }

    fn access_item(&self, index: usize, label: &str) -> Option<Node> {
        let open = self.is_expanded(index)?;
        let size = self.section_rects().len();
        Some(expandable(part(Role::Button, label, index, size), open))
    }
}

/// Part 0 is the play button, part 1 the scrubber. The card has no setter: for
/// `SetValue`, as for `Increment` and `Decrement`, the app sends `Right` or
/// `Left` to `on_key`, each of which moves the scrubber by 0.01. `Up` and
/// `Down` do nothing on the card.
impl Accessible for GlassMediaCard {
    fn access_node(&self, label: &str) -> Node {
        let mut node = named(Role::Group, label, &[Action::Focus]);
        node.set_size_of_set(2);
        node
    }

    fn access_item(&self, index: usize, label: &str) -> Option<Node> {
        match index {
            0 => Some(play(label, self.is_playing())),
            // The node of a slider at the same place; its bounds do not matter.
            1 => Some(
                GlassSlider::new(UiRect::new(0.0, 0.0, 0.0, 0.0), self.progress())
                    .access_node(label),
            ),
            _ => None,
        }
    }
}

/// Part 0 is the play button, part 1 the progress bar. It takes no keys.
impl Accessible for GlassMiniPlayer {
    fn access_node(&self, label: &str) -> Node {
        let mut node = named(Role::Group, label, &[]);
        node.set_size_of_set(2);
        node
    }

    fn access_item(&self, index: usize, label: &str) -> Option<Node> {
        match index {
            0 => Some(play(label, self.is_playing())),
            1 => {
                let mut node = named(Role::ProgressIndicator, label, &[]);
                node.set_numeric_value(f64::from(finite_or(self.progress(), 0.0)));
                node.set_min_numeric_value(0.0);
                node.set_max_numeric_value(1.0);
                Some(node)
            }
            _ => None,
        }
    }
}

/// A button; the presence it shows is its description.
impl Accessible for GlassAvatarRing {
    fn access_node(&self, label: &str) -> Node {
        let mut node = named(Role::Button, label, &[Action::Click, Action::Focus]);
        node.set_description(match self.presence() {
            PresenceState::Online => "Online",
            PresenceState::Away => "Away",
            PresenceState::Busy => "Busy",
            PresenceState::Offline => "Offline",
        });
        node
    }
}
