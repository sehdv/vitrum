//! Accessibility tree, checked against `accesskit_consumer`, which panics on invalid trees.

use accesskit_consumer::{NodeRef, Tree, TreeChangeHandler};
use vitrum::accesskit::{Node, NodeId, Rect, Role, Toggled, TreeId, TreeUpdate};
use vitrum::components::UiRect;
use vitrum::{AccessTree, FocusId};

const ROOT: NodeId = NodeId(0);

struct Quiet;

impl TreeChangeHandler for Quiet {
    fn node_added(&mut self, _: &NodeRef) {}
    fn node_updated(&mut self, _: &NodeRef, _: &NodeRef) {}
    fn focus_moved(&mut self, _: Option<&NodeRef>, _: Option<&NodeRef>) {}
    fn node_removed(&mut self, _: &NodeRef) {}
}

fn rect(x: f32, y: f32, width: f32, height: f32) -> UiRect {
    UiRect {
        x,
        y,
        width,
        height,
    }
}

fn button(label: &str) -> Node {
    let mut node = Node::new(Role::Button);
    node.set_label(label);
    node
}

fn children(update: &TreeUpdate) -> Vec<FocusId> {
    let (_, root) = &update.nodes.iter().find(|(id, _)| *id == ROOT).unwrap();
    root.children()
        .iter()
        .map(|&id| AccessTree::focus_id(id).unwrap())
        .collect()
}

fn node_of(update: &TreeUpdate, id: FocusId) -> &Node {
    let found = update
        .nodes
        .iter()
        .find(|(node, _)| AccessTree::focus_id(*node) == Some(id));
    &found.unwrap().1
}

#[test]
fn node_ids_round_trip_and_never_meet_the_root() {
    let mut tree = AccessTree::new("ids");
    let ids = [0, 1, 7, u32::MAX - 1, u32::MAX];
    for id in ids {
        tree.set(id, rect(0.0, 0.0, 1.0, 1.0), button("b"));
    }
    let update = tree.update(None);
    assert_eq!(children(&update), ids);
    let mut node_ids: Vec<u64> = update.nodes.iter().map(|(id, _)| id.0).collect();
    node_ids.sort_unstable();
    node_ids.dedup();
    assert_eq!(node_ids.len(), ids.len() + 1);
    for foreign in [0, u64::from(u32::MAX) + 2, u64::MAX] {
        assert_eq!(AccessTree::focus_id(NodeId(foreign)), None, "{foreign}");
    }
}

#[test]
fn root_is_a_titled_window_in_the_root_tree() {
    let update = AccessTree::new("Settings \u{e9}").update(Some(3));
    let [(id, root)] = update.nodes.as_slice() else {
        panic!("an empty tree has only its root");
    };
    assert_eq!(
        (*id, root.role(), root.label()),
        (ROOT, Role::Window, Some("Settings \u{e9}"))
    );
    assert_eq!(update.tree.as_ref().map(|t| t.root), Some(ROOT));
    assert_eq!((update.tree_id, update.focus), (TreeId::ROOT, ROOT));
}

#[test]
fn replacing_keeps_the_place_and_setting_again_goes_last() {
    let mut tree = AccessTree::new("order");
    let area = rect(0.0, 0.0, 1.0, 1.0);
    for id in [5, 2, 9] {
        tree.set(id, area, button("old"));
    }
    tree.set(2, area, button("new"));
    assert_eq!(children(&tree.update(None)), [5, 2, 9]);
    assert_eq!(node_of(&tree.update(None), 2).label(), Some("new"));
    tree.remove(100);
    assert_eq!(children(&tree.update(None)), [5, 2, 9]);
    tree.remove(5);
    assert_eq!(tree.update(Some(5)).focus, ROOT);
    tree.set(5, area, button("back"));
    assert_eq!(children(&tree.update(None)), [2, 9, 5]);
}

#[test]
fn bounds_are_corners_and_never_nan_or_inverted() {
    const MAX: f32 = f32::MAX;
    const BIG: f64 = f32::MAX as f64;
    let (nan, inf) = (f32::NAN, f32::INFINITY);
    let cases = [
        ((10.0, 20.0, 30.0, 40.0), (10.0, 20.0, 40.0, 60.0)),
        ((0.5, 0.25, 1.5, 2.25), (0.5, 0.25, 2.0, 2.5)),
        ((-50.0, -60.0, 10.0, 10.0), (-50.0, -60.0, -40.0, -50.0)),
        ((1.0, 2.0, -3.0, -4.0), (1.0, 2.0, 1.0, 2.0)),
        ((1.0, 2.0, nan, nan), (1.0, 2.0, 1.0, 2.0)),
        ((1.0, 2.0, inf, -inf), (1.0, 2.0, 1.0, 2.0)),
        ((nan, inf, 3.0, 4.0), (0.0, 0.0, 3.0, 4.0)),
        ((-inf, nan, 3.0, 4.0), (0.0, 0.0, 3.0, 4.0)),
        ((MAX, MAX, MAX, MAX), (BIG, BIG, 2.0 * BIG, 2.0 * BIG)),
        ((-MAX, -MAX, MAX, MAX), (-BIG, -BIG, 0.0, 0.0)),
    ];
    for ((x, y, w, h), (x0, y0, x1, y1)) in cases {
        let mut tree = AccessTree::new("bounds");
        tree.set(1, rect(x, y, w, h), button("b"));
        assert_eq!(
            node_of(&tree.update(None), 1).bounds(),
            Some(Rect { x0, y0, x1, y1 }),
            "{x} {y} {w} {h}"
        );
    }
}

#[test]
fn keeps_the_node_but_drops_its_children() {
    let mut node = Node::new(Role::CheckBox);
    node.set_label("Wi-Fi");
    node.set_value("on");
    node.set_toggled(Toggled::True);
    node.set_bounds(Rect {
        x0: 9.0,
        y0: 9.0,
        x1: 9.0,
        y1: 9.0,
    });
    node.push_child(NodeId(1234));
    let mut tree = AccessTree::new("keep");
    tree.set(4, rect(1.0, 2.0, 3.0, 4.0), node);
    let update = tree.update(Some(4));
    let got = node_of(&update, 4);
    assert_eq!(
        (got.role(), got.label(), got.value(), got.toggled()),
        (
            Role::CheckBox,
            Some("Wi-Fi"),
            Some("on"),
            Some(Toggled::True)
        )
    );
    assert_eq!(got.bounds().map(|b| (b.x1, b.y1)), Some((4.0, 6.0)));
    assert!(got.children().is_empty());
    Tree::new(update, true);
}

#[test]
fn random_changes_always_give_the_consumer_a_valid_matching_tree() {
    const IDS: [FocusId; 7] = [0, 1, 2, 3, 100, u32::MAX - 1, u32::MAX];
    for seed in 1..=40_u64 {
        let mut state = seed;
        let mut random = move |n: usize| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state % n as u64) as usize
        };
        let mut tree = AccessTree::new("random");
        let mut model: Vec<(FocusId, String, f32)> = Vec::new();
        let mut consumer = Tree::new(tree.update(None), true);
        for step in 0..200 {
            let id = IDS[random(IDS.len())];
            if random(3) == 0 {
                tree.remove(id);
                model.retain(|m| m.0 != id);
            } else {
                let (label, x) = (format!("{seed}-{step}"), random(500) as f32);
                tree.set(id, rect(x, 0.0, 1.0, 1.0), button(&label));
                match model.iter_mut().find(|m| m.0 == id) {
                    Some(m) => *m = (id, label, x),
                    None => model.push((id, label, x)),
                }
            }
            let focused = (random(4) > 0).then(|| IDS[random(IDS.len())]);
            consumer.update_and_process_changes(tree.update(focused), &mut Quiet);

            let got: Vec<_> = consumer
                .state()
                .root()
                .children()
                .map(|n| {
                    let id = AccessTree::focus_id(n.locate().0).unwrap();
                    let x = n.raw_bounds().unwrap().x0 as f32;
                    (id, n.label().unwrap(), x)
                })
                .collect();
            assert_eq!(got, model, "seed {seed} step {step}");
            let focus = consumer.state().focus_id().unwrap();
            let focus = consumer.state().locate_node(focus).unwrap().0;
            assert_eq!(
                AccessTree::focus_id(focus),
                focused.filter(|f| model.iter().any(|m| m.0 == *f)),
                "seed {seed} step {step}"
            );
        }
    }
}

/// Every mix of ordinary and hostile values in the four fields, against the rule
/// stated by itself: a bad origin is 0, a bad or negative size is 0.
#[test]
fn every_mix_of_field_values_gives_a_finite_upright_rectangle() {
    let values = [
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
        f32::MAX,
        -f32::MAX,
        f32::MIN_POSITIVE,
        -0.0,
        0.0,
        -1.5,
        1.0e7,
        3.25,
    ];
    let origin = |v: f32| if v.is_finite() { f64::from(v) } else { 0.0 };
    let size = |v: f32| origin(v).max(0.0);
    let mut tree = AccessTree::new("bounds");
    let mut cases = 0;
    for x in values {
        for y in values {
            for w in values {
                for h in values {
                    tree.set(1, rect(x, y, w, h), button("b"));
                    let got = node_of(&tree.update(None), 1).bounds().unwrap();
                    let (x0, y0) = (origin(x), origin(y));
                    let want = Rect {
                        x0,
                        y0,
                        x1: x0 + size(w),
                        y1: y0 + size(h),
                    };
                    assert_eq!(got, want, "{x} {y} {w} {h}");
                    assert!(got.x1 >= got.x0 && got.y1 >= got.y0 && got.x1.is_finite());
                    cases += 1;
                }
            }
        }
    }
    assert_eq!(cases, 11 * 11 * 11 * 11);
}

#[test]
fn ids_across_the_whole_range_round_trip_and_all_others_are_refused() {
    let mut cases = 0;
    for bit in 0..64 {
        for raw in [
            (1_u64 << bit) - 1,
            1 << bit,
            (1 << bit) + 1,
            u64::MAX >> bit,
        ] {
            let want = (1..=u64::from(u32::MAX) + 1)
                .contains(&raw)
                .then(|| (raw - 1) as u32);
            assert_eq!(AccessTree::focus_id(NodeId(raw)), want, "{raw}");
            cases += 1;
        }
    }
    assert_eq!(cases, 256);
}

/// A large tree of many roles, odd text and repeated calls.
#[test]
fn large_mixed_trees_stay_valid_and_repeatable() {
    let roles = [
        Role::Window,
        Role::Button,
        Role::Slider,
        Role::CheckBox,
        Role::RadioButton,
        Role::Tab,
        Role::ComboBox,
        Role::Dialog,
        Role::Label,
        Role::GenericContainer,
        Role::Unknown,
    ];
    let title = "\0 \r\n \u{1F600} ".repeat(2000);
    let mut tree = AccessTree::new(&title);
    let ids: Vec<u32> = (0..3000_u32)
        .map(|i| i.wrapping_mul(2_654_435_761))
        .collect();
    for (i, &id) in ids.iter().enumerate() {
        let mut node = Node::new(roles[i % roles.len()]);
        node.set_children(vec![NodeId(0), NodeId(u64::from(id) + 1)]);
        tree.set(id, rect(i as f32, 0.0, 1.0, 1.0), node);
    }
    let update = tree.update(Some(ids[1234]));
    assert_eq!(
        update,
        tree.update(Some(ids[1234])),
        "reading changes nothing"
    );
    assert_eq!(update, tree.clone().update(Some(ids[1234])));
    assert_eq!(children(&update), ids);
    let mut consumer = Tree::new(update, false);
    assert_eq!(consumer.state().root().label(), Some(title));
    assert_eq!(consumer.state().root().children().count(), ids.len());
    for &id in &ids {
        tree.remove(id);
        tree.remove(id);
    }
    consumer.update_and_process_changes(tree.update(Some(ids[1234])), &mut Quiet);
    assert_eq!(consumer.state().root().children().count(), 0);
}

#[test]
fn replacing_a_node_keeps_nothing_of_the_old_one() {
    let mut tree = AccessTree::new("replace");
    let mut old = button("old");
    old.set_value("v");
    old.set_toggled(Toggled::True);
    tree.set(1, rect(1.0, 1.0, 1.0, 1.0), old);
    tree.set(1, rect(5.0, 6.0, 1.0, 1.0), Node::new(Role::Slider));
    let update = tree.update(Some(1));
    let mut want = Node::new(Role::Slider);
    want.set_bounds(Rect {
        x0: 5.0,
        y0: 6.0,
        x1: 6.0,
        y1: 7.0,
    });
    assert_eq!(node_of(&update, 1), &want);
    assert_eq!(update.nodes.len(), 2);
}
