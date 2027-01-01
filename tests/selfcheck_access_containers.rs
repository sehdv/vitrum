//! Nodes of the overlays and live regions, against the ARIA Authoring Practices.
//!
//! Sources of the roles: "Dialog (Modal)" (modal), "Dialog" (drawer, bottom
//! sheet, spotlight), "Menu" (action sheet, popover, radial menu), "Toolbar"
//! (context bar), "Tooltip", "Alert" (warnings and errors), the ARIA `status`
//! role (toast, the other banners) and the `list` role (notification stack).

use accesskit_consumer::{NodeRef, Tree, TreeChangeHandler, common_filter};
use vitrum::accesskit::{Action, Live, Node, Role};
use vitrum::components::action_sheet::GlassActionSheet;
use vitrum::components::alert_banner::{AlertSeverity, GlassAlertBanner};
use vitrum::components::bottom_sheet::GlassBottomSheet;
use vitrum::components::context_bar::GlassContextBar;
use vitrum::components::drawer::{DrawerEdge, GlassDrawer};
use vitrum::components::modal::GlassModal;
use vitrum::components::notification_stack::GlassNotificationStack;
use vitrum::components::popover::GlassPopover;
use vitrum::components::radial_menu::GlassRadialMenu;
use vitrum::components::spotlight::GlassSpotlight;
use vitrum::components::toast::{GlassToast, ToastState};
use vitrum::components::tooltip::GlassTooltip;
use vitrum::components::{PointerEvent, UiRect};
use vitrum::{AccessTree, Accessible, KeyCode};

const ACTIONS: [Action; 7] = [
    Action::Click,
    Action::Focus,
    Action::Increment,
    Action::Decrement,
    Action::SetValue,
    Action::Expand,
    Action::Collapse,
];
const NONE: &[Action] = &[];
const CLICK: &[Action] = &[Action::Click];
const FOCUS: &[Action] = &[Action::Focus];

fn area() -> UiRect {
    UiRect::new(0.0, 0.0, 300.0, 200.0)
}

/// What a node and its parts must say.
struct Expected {
    role: Role,
    hidden: bool,
    actions: &'static [Action],
    parts: usize,
    part_role: Role,
}

const fn whole(role: Role, hidden: bool, actions: &'static [Action]) -> Expected {
    Expected {
        role,
        hidden,
        actions,
        parts: 0,
        part_role: Role::Unknown,
    }
}

fn actions_of(node: &Node) -> Vec<Action> {
    ACTIONS
        .into_iter()
        .filter(|&action| node.supports_action(action))
        .collect()
}

fn check(control: &dyn Accessible, expected: &Expected, context: &str) {
    let node = control.access_node("N");
    assert_eq!(node.role(), expected.role, "{context}");
    assert_eq!(node.label(), Some("N"), "{context}");
    assert_eq!(node.is_hidden(), expected.hidden, "{context}");
    assert_eq!(actions_of(&node), expected.actions, "{context}");
    if expected.parts > 0 {
        assert_eq!(node.size_of_set(), Some(expected.parts), "{context}");
    }
    for index in 0..expected.parts {
        let part = control.access_item(index, "P").expect("a part");
        assert_eq!(part.role(), expected.part_role, "{context}");
        assert_eq!(part.label(), Some("P"), "{context}");
        assert_eq!(part.is_hidden(), expected.hidden, "{context}");
        assert_eq!(part.position_in_set(), Some(index), "{context}");
        assert_eq!(part.size_of_set(), Some(expected.parts), "{context}");
        let click = if expected.hidden { NONE } else { CLICK };
        assert_eq!(actions_of(&part), click, "{context}");
    }
    for index in [expected.parts, expected.parts + 1, usize::MAX] {
        assert!(control.access_item(index, "P").is_none(), "{context}");
    }
}

#[test]
fn a_modal_is_a_modal_dialog_only_while_open() {
    let open = |open| {
        let actions = if open { FOCUS } else { NONE };
        whole(Role::Dialog, !open, actions)
    };
    let mut modal = GlassModal::new(area(), 200.0, 100.0, 12.0);
    let verify = |modal: &GlassModal, is_open: bool| {
        check(modal, &open(is_open), "modal");
        assert_eq!(modal.access_node("N").is_modal(), is_open);
    };
    verify(&modal, false);
    modal.set_open(true);
    verify(&modal, true);
    assert!(modal.on_key(KeyCode::Escape));
    verify(&modal, false);
    modal.set_open(true);
    assert!(modal.on_pointer(PointerEvent::Down { x: 1.0, y: 1.0 }));
    verify(&modal, false);
}

#[test]
fn drawer_sheet_and_spotlight_are_dialogs_that_hide() {
    let mut drawer = GlassDrawer::new(area(), DrawerEdge::Left, 100.0);
    check(&drawer, &whole(Role::Dialog, true, NONE), "drawer");
    drawer.set_open(true);
    check(&drawer, &whole(Role::Dialog, false, FOCUS), "drawer");
    assert!(!drawer.access_node("N").is_modal());
    assert!(drawer.on_key(KeyCode::Escape));
    check(&drawer, &whole(Role::Dialog, true, NONE), "drawer");

    for start in [false, true] {
        let mut sheet = GlassBottomSheet::new(area(), start);
        let mut spot = GlassSpotlight::new(area(), start);
        for is_open in [start, !start, start] {
            let expected = whole(Role::Dialog, !is_open, NONE);
            check(&sheet, &expected, "bottom sheet");
            check(&spot, &expected, "spotlight");
            assert!(!sheet.access_node("N").is_modal());
            assert!(!spot.access_node("N").is_modal());
            sheet.toggle();
            spot.toggle();
        }
    }
}

#[test]
fn a_spotlight_tells_its_query() {
    let mut spot = GlassSpotlight::new(area(), true);
    for query in ["", "glass", "two words", "\u{fc}\u{1f50d}", "a\nb"] {
        spot.set_query(query);
        assert_eq!(spot.access_node("N").value(), Some(query));
    }
}

#[test]
fn an_action_sheet_is_a_menu_of_its_actions() {
    for count in [0, 1, 3, 40] {
        let mut sheet = GlassActionSheet::new(area(), vec!["Copy".to_owned(); count], false);
        for is_open in [false, true, false] {
            let expected = Expected {
                parts: count,
                part_role: Role::MenuItem,
                ..whole(Role::Menu, !is_open, NONE)
            };
            check(&sheet, &expected, "action sheet");
            assert_eq!(sheet.access_node("N").size_of_set(), Some(count));
            sheet.toggle();
        }
    }
}

#[test]
fn an_alert_banner_is_a_live_region_by_severity() {
    let mut banner = GlassAlertBanner::new(area(), AlertSeverity::Info);
    for _ in 0..8 {
        let (role, live) = match banner.state().0 {
            AlertSeverity::Info | AlertSeverity::Success => (Role::Status, Live::Polite),
            AlertSeverity::Warning | AlertSeverity::Error => (Role::Alert, Live::Assertive),
        };
        check(&banner, &whole(role, false, NONE), "banner");
        assert_eq!(banner.access_node("N").live(), Some(live));
        banner.cycle_severity();
    }
}

#[test]
fn a_toast_is_a_polite_status_that_hides() {
    let shown = whole(Role::Status, false, NONE);
    let gone = whole(Role::Status, true, NONE);
    let mut toast = GlassToast::new(150.0, 10.0);
    check(&toast, &gone, "new");
    toast.show_compact(f32::NAN, f32::INFINITY, None);
    check(&toast, &shown, "compact");
    toast.expand(200.0, 80.0);
    check(&toast, &shown, "expanded");
    toast.dismiss();
    check(&toast, &gone, "dismissed");
    toast.show_compact(120.0, 32.0, Some(1.0));
    toast.step(2.0);
    check(&toast, &gone, "timed out");
    assert_eq!(toast.access_node("N").live(), Some(Live::Polite));
}

fn parts(role: Role, hidden: bool, count: usize, part_role: Role) -> Expected {
    Expected {
        parts: count,
        part_role,
        ..whole(role, hidden, if hidden { NONE } else { FOCUS })
    }
}

#[test]
fn a_popover_is_a_menu_until_it_closes() {
    for count in [0, 1, 4] {
        // A popover has one row at least.
        let rows = count.max(1);
        let make = || GlassPopover::new(0.0, 0.0, 100.0, count, 30.0);
        let open = parts(Role::Menu, false, rows, Role::MenuItem);
        let closed = parts(Role::Menu, true, rows, Role::MenuItem);
        let mut popover = make();
        check(&popover, &open, "open");
        popover.on_key(KeyCode::Down);
        check(&popover, &open, "highlighted");
        popover.on_key(KeyCode::Enter);
        check(&popover, &closed, "chosen");
        let mut popover = make();
        popover.on_key(KeyCode::Escape);
        check(&popover, &closed, "escaped");
    }
}

#[test]
fn a_radial_menu_is_a_menu_of_its_sectors() {
    for sectors in [2, 5, 12] {
        let shown = |hidden| parts(Role::Menu, hidden, sectors, Role::MenuItem);
        let mut menu = GlassRadialMenu::new(20.0, 90.0, sectors);
        check(&menu, &shown(true), "new");
        menu.open_at(f32::NAN, 50.0);
        check(&menu, &shown(false), "open");
        menu.on_key(KeyCode::Right);
        check(&menu, &shown(false), "hovered");
        menu.on_key(KeyCode::Escape);
        check(&menu, &shown(true), "escaped");
        menu.open_at(0.0, 0.0);
        menu.close();
        check(&menu, &shown(true), "closed");
    }
}

#[test]
fn a_context_bar_is_a_toolbar_while_visible() {
    for count in [0, 1, 6] {
        let actions = count.max(1);
        let shown = |hidden| parts(Role::Toolbar, hidden, actions, Role::Button);
        let mut bar = GlassContextBar::new(count);
        check(&bar, &shown(true), "new");
        bar.show_above(area(), 200.0, 36.0, area());
        check(&bar, &shown(false), "shown");
        bar.on_key(KeyCode::Right);
        check(&bar, &shown(false), "hovered");
        bar.on_key(KeyCode::Enter);
        check(&bar, &shown(true), "chosen");
        bar.show_above(area(), f32::NAN, f32::NAN, area());
        bar.hide();
        check(&bar, &shown(true), "hidden");
    }
}

#[test]
fn a_tooltip_is_there_only_while_visible() {
    let shown = |hidden| whole(Role::Tooltip, hidden, NONE);
    let mut tip = GlassTooltip::new();
    check(&tip, &shown(true), "new");
    tip.show_for_anchor(area(), 80.0, 20.0, area(), 8.0);
    check(&tip, &shown(false), "shown");
    tip.hide();
    check(&tip, &shown(true), "hidden");
}

#[test]
fn a_notification_stack_is_a_live_list_of_its_live_cards() {
    let listed = |count| Expected {
        parts: count,
        part_role: Role::ListItem,
        ..whole(Role::List, false, FOCUS)
    };
    let mut stack = GlassNotificationStack::new([0.0, 0.0], 300.0, 60.0, 3);
    let verify = |stack: &GlassNotificationStack, count| {
        check(stack, &listed(count), "stack");
        let node = stack.access_node("N");
        assert_eq!(node.live(), Some(Live::Polite));
        assert_eq!(node.size_of_set(), Some(count));
    };
    verify(&stack, 0);
    let first = stack.push(1.0);
    stack.push(50.0);
    verify(&stack, 2);
    // A card that fades out is no part, though the stack still draws it.
    assert!(stack.dismiss(first));
    verify(&stack, 1);
    assert_eq!(stack.len(), 2);
    for _ in 0..20 {
        stack.push(50.0);
    }
    verify(&stack, 3);
    stack.on_key(KeyCode::Down);
    stack.on_key(KeyCode::Delete);
    verify(&stack, 2);
    for _ in 0..400 {
        stack.step(0.25);
    }
    verify(&stack, 0);
}

struct Quiet;

impl TreeChangeHandler for Quiet {
    fn node_added(&mut self, _: &NodeRef) {}
    fn node_updated(&mut self, _: &NodeRef, _: &NodeRef) {}
    fn focus_moved(&mut self, _: Option<&NodeRef>, _: Option<&NodeRef>) {}
    fn node_removed(&mut self, _: &NodeRef) {}
}

fn tree_of(nodes: Vec<Node>) -> AccessTree {
    let mut tree = AccessTree::new("Window");
    for (id, node) in (1..).zip(nodes) {
        tree.set(id, area(), node);
    }
    tree
}

/// Every control, made with hostile geometry, in the state `open` asks for.
fn everything(open: bool) -> Vec<Box<dyn Accessible>> {
    let wild = UiRect::new(f32::NAN, f32::INFINITY, -1.0, f32::NAN);
    let mut modal = GlassModal::new(wild, f32::NAN, f32::INFINITY, -1.0);
    modal.set_open(open);
    let mut drawer = GlassDrawer::new(wild, DrawerEdge::Bottom, f32::NAN);
    drawer.set_open(open);
    let mut toast = GlassToast::new(f32::NAN, f32::INFINITY);
    if open {
        toast.expand(f32::NAN, f32::NAN);
    }
    let mut popover = GlassPopover::new(f32::NAN, f32::INFINITY, f32::NAN, 3, f32::NAN);
    let mut radial = GlassRadialMenu::new(f32::NAN, f32::INFINITY, usize::MAX);
    let mut bar = GlassContextBar::new(3);
    let mut tip = GlassTooltip::new();
    let mut stack = GlassNotificationStack::new([f32::NAN; 2], f32::NAN, f32::NAN, usize::MAX);
    if open {
        radial.open_at(f32::INFINITY, f32::NAN);
        bar.show_above(wild, f32::NAN, f32::NAN, wild);
        tip.show_for_anchor(wild, f32::NAN, f32::NAN, area(), f32::NAN);
        stack.push(f32::NAN);
    } else {
        popover.on_key(KeyCode::Escape);
    }
    vec![
        Box::new(popover),
        Box::new(radial),
        Box::new(bar),
        Box::new(tip),
        Box::new(stack),
        Box::new(modal),
        Box::new(drawer),
        Box::new(GlassBottomSheet::new(wild, open)),
        Box::new(GlassSpotlight::new(wild, open)),
        Box::new(GlassActionSheet::new(wild, vec![String::new(); 3], open)),
        Box::new(GlassAlertBanner::new(wild, AlertSeverity::Error)),
        Box::new(toast),
    ]
}

/// Open and closed in turn: the tree takes every node and part, and every click
/// offered can be invoked through Windows (no toggled, selected or expanded
/// state stands in its way).
#[test]
fn the_tree_takes_every_node_and_windows_can_press_it() {
    let mut consumer = Tree::new(tree_of(vec![]).update(None), false);
    for open in [true, false, true] {
        for control in everything(open) {
            let parts = (0..).map_while(|index| control.access_item(index, "P"));
            let nodes: Vec<Node> = std::iter::once(control.access_node("N"))
                .chain(parts)
                .collect();
            for node in &nodes {
                assert_eq!(node.numeric_value(), None);
                if node.supports_action(Action::Click) {
                    assert_eq!(node.toggled(), None, "{:?}", node.role());
                    assert_eq!(node.is_selected(), None, "{:?}", node.role());
                    assert_eq!(node.is_expanded(), None, "{:?}", node.role());
                }
            }
            consumer.update_and_process_changes(tree_of(nodes).update(Some(1)), &mut Quiet);
        }
    }
}

/// A control under random inputs, and what its own getters say about it.
trait Subject: Accessible {
    fn poke(&mut self, op: usize, key: KeyCode, event: PointerEvent);
    /// Whether it is there, and its number of parts.
    fn truth(&self) -> (bool, usize);
}

macro_rules! subject {
    ($control:ty, |$c:ident, $op:ident, $key:ident, $event:ident| $act:expr, |$me:ident| $truth:expr) => {
        impl Subject for $control {
            fn poke(&mut self, $op: usize, $key: KeyCode, $event: PointerEvent) {
                let $c = self;
                let _ = ($op, $key, $event);
                $act
            }
            fn truth(&self) -> (bool, usize) {
                let $me = self;
                $truth
            }
        }
    };
}

subject!(
    GlassModal,
    |c, op, key, event| match op {
        0 => c.set_open(true),
        1 => drop(c.on_key(key)),
        2 => drop(c.on_pointer(event)),
        _ => drop(c.step(0.1)),
    },
    |c| (c.is_open(), 0)
);
subject!(
    GlassDrawer,
    |c, op, key, event| match op {
        0 => c.set_open(true),
        1 => drop(c.on_key(key)),
        2 => drop(c.on_pointer(event)),
        _ => drop(c.step(0.1)),
    },
    |c| (c.is_open(), 0)
);
subject!(
    GlassBottomSheet,
    |c, op, key, event| match op {
        0 => c.toggle(),
        _ => drop(c.step(0.1)),
    },
    |c| (c.is_open(), 0)
);
subject!(
    GlassSpotlight,
    |c, op, key, event| match op {
        0 => c.toggle(),
        1 => c.set_query("q"),
        _ => drop(c.step(0.1)),
    },
    |c| (c.is_open(), 0)
);
subject!(
    GlassActionSheet,
    |c, op, key, event| if op == 0 {
        c.toggle()
    },
    |c| (c.is_open(), c.actions().len())
);
subject!(
    GlassAlertBanner,
    |c, op, key, event| if op == 0 {
        c.cycle_severity()
    },
    |c| (!c.state().1, 0)
);
subject!(
    GlassToast,
    |c, op, key, event| match op {
        0 => c.show_compact(100.0, 30.0, Some(0.3)),
        1 => c.expand(200.0, 60.0),
        2 => c.dismiss(),
        _ => drop(c.step(0.25)),
    },
    |c| (c.state() != ToastState::Hidden, 0)
);
subject!(
    GlassPopover,
    |c, op, key, event| match op {
        0 => *c = GlassPopover::new(0.0, 0.0, 100.0, 3, 30.0),
        1 => drop(c.on_key(key)),
        2 => drop(c.on_pointer(event)),
        _ => drop(c.step(0.1)),
    },
    |c| (c.is_open(), c.count())
);
subject!(
    GlassRadialMenu,
    |c, op, key, event| match op {
        0 => c.open_at(100.0, 100.0),
        1 => drop(c.on_key(key)),
        2 => drop(c.on_pointer(event)),
        _ => c.close(),
    },
    |c| (c.is_open(), c.count())
);
subject!(
    GlassContextBar,
    |c, op, key, event| match op {
        0 => c.show_above(area(), 200.0, 36.0, area()),
        1 => drop(c.on_key(key)),
        2 => drop(c.on_pointer(event)),
        _ => c.hide(),
    },
    |c| (c.is_visible(), c.count())
);
subject!(
    GlassTooltip,
    |c, op, key, event| match op {
        0 => c.show_for_anchor(area(), 80.0, 20.0, area(), 8.0),
        1 => c.hide(),
        _ => drop(c.step(0.1)),
    },
    |c| (c.is_visible(), 0)
);
subject!(
    GlassNotificationStack,
    |c, op, key, event| match op {
        0 => drop(c.push(0.3)),
        1 => drop(c.on_key(key)),
        2 => drop(c.on_pointer(event)),
        _ => drop(c.step(0.25)),
    },
    |c| (true, c.ids().count())
);

fn subjects(count: usize) -> Vec<Box<dyn Subject>> {
    vec![
        Box::new(GlassModal::new(area(), 100.0, 80.0, 8.0)),
        Box::new(GlassDrawer::new(area(), DrawerEdge::Right, 100.0)),
        Box::new(GlassBottomSheet::new(area(), false)),
        Box::new(GlassSpotlight::new(area(), false)),
        Box::new(GlassActionSheet::new(
            area(),
            vec!["\u{fc}".into(); count],
            false,
        )),
        Box::new(GlassAlertBanner::new(area(), AlertSeverity::Info)),
        Box::new(GlassToast::new(150.0, 10.0)),
        Box::new(GlassPopover::new(0.0, 0.0, 100.0, count, 30.0)),
        Box::new(GlassRadialMenu::new(20.0, 90.0, count)),
        Box::new(GlassContextBar::new(count)),
        Box::new(GlassTooltip::new()),
        Box::new(GlassNotificationStack::new([0.0, 0.0], 300.0, 60.0, count)),
    ]
}

/// What Windows does with a node, asked of the consumer it is built on: a node
/// with a click must be invocable, and a hidden one offers nothing.
struct Windows;

impl Windows {
    fn check(node: &NodeRef) {
        let data = node.data();
        if data.supports_action(Action::Click) {
            assert!(node.is_invocable(&common_filter), "{:?}", data.role());
        }
        if data.is_hidden() {
            let offered = ACTIONS.into_iter().any(|a| data.supports_action(a));
            assert!(!offered, "{:?}", data.role());
        }
        // accesskit_windows 0.35.3 adds 1 to the position in an `i32`.
        if let Some(position) = data.position_in_set() {
            assert!(position < i32::MAX as usize, "{position}");
        }
        // It reads out a new card only if the card itself is in a live region.
        if data.role() == Role::ListItem {
            assert_eq!(node.live(), Live::Polite);
            assert!(node.label().is_some());
        }
    }
}

impl TreeChangeHandler for Windows {
    fn node_added(&mut self, node: &NodeRef) {
        Self::check(node);
    }
    fn node_updated(&mut self, _: &NodeRef, node: &NodeRef) {
        Self::check(node);
    }
    fn focus_moved(&mut self, _: Option<&NodeRef>, _: Option<&NodeRef>) {}
    fn node_removed(&mut self, _: &NodeRef) {}
}

#[test]
fn random_inputs_keep_nodes_true_to_the_getters() {
    let mut seed = 0x2545_f491_4f6c_dd1d_u64;
    let mut pick = move |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % n as u64) as usize
    };
    let keys = [
        KeyCode::Up,
        KeyCode::Down,
        KeyCode::Left,
        KeyCode::Right,
        KeyCode::Home,
        KeyCode::End,
        KeyCode::Enter,
        KeyCode::Space,
        KeyCode::Escape,
        KeyCode::Delete,
    ];
    let mut checked = 0;
    for round in 0..150 {
        let count = pick(14);
        for (which, mut control) in subjects(count).into_iter().enumerate() {
            let mut consumer = Tree::new(tree_of(vec![]).update(None), false);
            for _ in 0..30 {
                let x = [-5.0, 3.0, 50.0, 150.0, 900.0, f32::NAN][pick(6)];
                let y = [0.0, 14.0, 40.0, 100.0, 900.0, f32::INFINITY][pick(6)];
                let event = match pick(4) {
                    0 => PointerEvent::Down { x, y },
                    1 => PointerEvent::Move { x, y },
                    2 => PointerEvent::Up { x, y },
                    _ => PointerEvent::Leave,
                };
                control.poke(pick(4), keys[pick(keys.len())], event);
                let (shown, size) = control.truth();
                let context = format!("control {which} count {count} round {round}");
                let node = control.access_node("N");
                assert_eq!(node.is_hidden(), !shown, "{context}");
                let parts: Vec<Node> = (0..)
                    .map_while(|index| control.access_item(index, "P"))
                    .take(100)
                    .collect();
                assert_eq!(parts.len(), size, "{context}");
                for (index, part) in parts.iter().enumerate() {
                    assert_eq!(part.is_hidden(), !shown, "{context}");
                    assert_eq!(part.position_in_set(), Some(index), "{context}");
                    assert_eq!(part.supports_action(Action::Click), shown, "{context}");
                }
                let nodes = std::iter::once(node).chain(parts).collect();
                consumer.update_and_process_changes(tree_of(nodes).update(None), &mut Windows);
                checked += 1;
            }
        }
    }
    assert_eq!(checked, 150 * 12 * 30);
}

#[test]
fn huge_counts_stay_within_what_windows_can_number() {
    let huge: [Box<dyn Accessible>; 2] = [
        Box::new(GlassPopover::new(0.0, 0.0, 100.0, usize::MAX, 30.0)),
        Box::new(GlassContextBar::new(usize::MAX)),
    ];
    let last = i32::MAX as usize - 1;
    for control in huge {
        let mut consumer = Tree::new(tree_of(vec![]).update(None), false);
        for index in [0, 1, last - 1, last, last + 1, usize::MAX - 1, usize::MAX] {
            let part = control.access_item(index, "P");
            assert_eq!(part.is_some(), index <= last, "{index}");
            let nodes = part.into_iter().collect();
            consumer.update_and_process_changes(tree_of(nodes).update(None), &mut Windows);
        }
    }
}
