//! The accessibility nodes of one window, collected for AccessKit.

use accesskit::{Node, NodeId, Rect, Role, TreeId, TreeInfo, TreeUpdate};

use crate::components::UiRect;
use crate::focus::FocusId;

const ROOT: NodeId = NodeId(0);

/// A control that can describe itself to screen readers.
///
/// An app must be ready for `Click`, `Focus`, `Increment`, `Decrement`, `SetValue`, `Expand` and `Collapse` actions.
///
/// ```
/// use vitrum::accesskit::Role;
/// use vitrum::components::UiRect;
/// use vitrum::components::slider::GlassSlider;
/// use vitrum::{AccessTree, Accessible};
///
/// let bounds = UiRect::new(20.0, 20.0, 200.0, 8.0);
/// let node = GlassSlider::new(bounds, 0.4).access_node("Volume");
/// assert_eq!(node.role(), Role::Slider);
/// let mut tree = AccessTree::new("Player");
/// tree.set(1, bounds, node);
/// ```
pub trait Accessible {
    /// Returns the node of the control's present state, named `label`.
    fn access_node(&self, label: &str) -> Node;

    /// Returns part `index` of a group (a radio button, a tab, an option),
    /// named `label`; `None` when there is no such part. The app gives each
    /// part an id of its own.
    fn access_item(&self, index: usize, label: &str) -> Option<Node> {
        let _ = (index, label);
        None
    }
}

/// The controls of a window as accessibility nodes, all children of the window.
#[derive(Debug, Clone)]
pub struct AccessTree {
    title: String,
    /// In order of adding.
    nodes: Vec<(FocusId, Node)>,
}

impl AccessTree {
    /// Creates a tree with only the window itself, named `title`.
    #[must_use]
    pub fn new(title: &str) -> Self {
        Self {
            title: title.to_owned(),
            nodes: Vec::new(),
        }
    }

    /// Adds the node of control `id`, or replaces it in its place.
    ///
    /// `bounds` is in window pixels and replaces the bounds of `node`. Any
    /// children of `node` are removed: the tree is flat, and AccessKit rejects
    /// a child that is not in it.
    pub fn set(&mut self, id: FocusId, bounds: UiRect, mut node: Node) {
        let UiRect {
            x,
            y,
            width,
            height,
        } = UiRect::new(bounds.x, bounds.y, bounds.width, bounds.height);
        let (x0, y0) = (f64::from(x), f64::from(y));
        node.set_bounds(Rect {
            x0,
            y0,
            x1: x0 + f64::from(width),
            y1: y0 + f64::from(height),
        });
        node.clear_children();
        match self.nodes.iter_mut().find(|(other, _)| *other == id) {
            Some((_, old)) => *old = node,
            None => self.nodes.push((id, node)),
        }
    }

    /// Removes the node of control `id`; an unknown id does nothing.
    pub fn remove(&mut self, id: FocusId) {
        self.nodes.retain(|(other, _)| *other != id);
    }

    /// Returns the whole tree. The focus is on the window when `focused` is
    /// `None` or not in the tree.
    #[must_use]
    pub fn update(&self, focused: Option<FocusId>) -> TreeUpdate {
        let mut root = Node::new(Role::Window);
        root.set_label(self.title.as_str());
        root.set_children(
            self.nodes
                .iter()
                .map(|(id, _)| node_id(*id))
                .collect::<Vec<_>>(),
        );
        let focus = focused
            .filter(|id| self.nodes.iter().any(|(other, _)| other == id))
            .map_or(ROOT, node_id);
        let children = self.nodes.iter().map(|(id, n)| (node_id(*id), n.clone()));
        TreeUpdate {
            nodes: std::iter::once((ROOT, root)).chain(children).collect(),
            tree: Some(TreeInfo::new(ROOT)),
            tree_id: TreeId::ROOT,
            focus,
        }
    }

    /// Returns the control behind a node; `None` for the window and for ids
    /// this tree never gives out.
    #[must_use]
    pub fn focus_id(node: NodeId) -> Option<FocusId> {
        node.0.checked_sub(1)?.try_into().ok()
    }
}

/// One above the control's id, which leaves 0 for the window.
fn node_id(id: FocusId) -> NodeId {
    NodeId(u64::from(id) + 1)
}
