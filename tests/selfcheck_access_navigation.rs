//! Screen reader nodes of the navigation controls and toolbars.
//!
//! Roles follow the ARIA Authoring Practices (navigation, breadcrumb, listbox,
//! toolbar, tabs and treeview patterns). What Windows can press follows
//! accesskit_consumer node.rs and accesskit_windows node.rs:980-999, which
//! sends no click for `Select` on an already selected item.

use accesskit_consumer::{FilterResult, NodeRef, Tree, TreeChangeHandler};
use vitrum::accesskit::{Action, AriaCurrent, Node, Role};
use vitrum::components::breadcrumb::GlassBreadcrumb;
use vitrum::components::carousel::GlassCarousel;
use vitrum::components::command_bar::{CommandKey, GlassCommandBar};
use vitrum::components::dock::GlassDock;
use vitrum::components::floating_toolbar::GlassFloatingToolbar;
use vitrum::components::navbar::GlassNavbar;
use vitrum::components::sidebar::{GlassSidebar, SidebarMode};
use vitrum::components::status_bar::{GlassStatusBar, StatusSlot};
use vitrum::components::tree_row::GlassTreeRow;
use vitrum::components::window_chrome::GlassTitleBar;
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
const FOCUS: &[Action] = &[Action::Focus];
const CLOSED_BRANCH: &[Action] = &[Action::Click, Action::Focus, Action::Expand];
const OPEN_BRANCH: &[Action] = &[Action::Click, Action::Focus, Action::Collapse];

fn area() -> UiRect {
    UiRect::new(0.0, 0.0, 300.0, 40.0)
}

fn actions_of(node: &Node) -> Vec<Action> {
    ACTIONS
        .into_iter()
        .filter(|&action| node.supports_action(action))
        .collect()
}

fn sidebar(mode: SidebarMode) -> GlassSidebar {
    let mut sidebar = GlassSidebar::new(0.0, 0.0, 400.0, 48.0, 220.0);
    sidebar.set_mode(mode);
    sidebar
}

fn navbar(count: usize, active: usize) -> GlassNavbar {
    GlassNavbar::from_widths(area(), &vec![60.0; count], 4.0, active)
}

fn breadcrumb(count: usize) -> GlassBreadcrumb {
    GlassBreadcrumb::new(0.0, 0.0, 28.0, 8.0, &vec![60.0; count])
}

fn commands(count: usize) -> GlassCommandBar {
    GlassCommandBar::new(0.0, 0.0, 300.0, 48.0, 36.0, count)
}

fn status(count: usize) -> GlassStatusBar {
    let mut bar = GlassStatusBar::new(area());
    for _ in 0..count {
        bar.push_pill(StatusSlot::Left, 40.0);
    }
    bar
}

struct Case {
    name: &'static str,
    control: Box<dyn Accessible>,
    role: Role,
    actions: &'static [Action],
    hidden: bool,
    /// Number and role of the parts.
    parts: usize,
    part_role: Role,
}

fn case(
    name: &'static str,
    control: impl Accessible + 'static,
    role: Role,
    actions: &'static [Action],
    parts: usize,
    part_role: Role,
) -> Case {
    Case {
        name,
        control: Box::new(control),
        role,
        actions,
        hidden: false,
        parts,
        part_role,
    }
}

fn hidden(case: Case) -> Case {
    Case {
        hidden: true,
        ..case
    }
}

#[rustfmt::skip]
fn cases() -> Vec<Case> {
    use Role::{Button, Group, Link, ListBox, ListBoxOption, Navigation, Tab, TitleBar, Toolbar, TreeItem, Unknown};
    let mut closed = commands(3);
    closed.on_key(CommandKey::Escape);
    let row = |open, selected| GlassTreeRow::new(area(), 2, open, selected);
    vec![
        case("compact sidebar", sidebar(SidebarMode::Compact), Navigation, CLOSED_BRANCH, 0, Unknown),
        case("expanded sidebar", sidebar(SidebarMode::Expanded), Navigation, OPEN_BRANCH, 0, Unknown),
        hidden(case("hidden sidebar", sidebar(SidebarMode::Hidden), Navigation, NONE, 0, Unknown)),
        case("navbar", navbar(3, 1), Navigation, FOCUS, 3, Button),
        case("breadcrumb", breadcrumb(3), Navigation, FOCUS, 3, Link),
        case("empty breadcrumb", breadcrumb(0), Navigation, FOCUS, 0, Link),
        case("command bar", commands(3), ListBox, FOCUS, 3, ListBoxOption),
        hidden(case("closed command bar", closed, ListBox, NONE, 3, ListBoxOption)),
        case("floating toolbar", GlassFloatingToolbar::new(area(), 4, 2), Toolbar, NONE, 4, Button),
        case("dock", GlassDock::new(area(), 5, 1.5), Toolbar, FOCUS, 5, Button),
        case("empty dock", GlassDock::new(area(), 0, f32::NAN), Toolbar, FOCUS, 1, Button),
        case("carousel", GlassCarousel::new(area(), 3), Group, FOCUS, 3, Tab),
        case("closed row", row(false, false), TreeItem, CLOSED_BRANCH, 0, Unknown),
        case("open selected row", row(true, true), TreeItem, OPEN_BRANCH, 0, Unknown),
        case("status bar", status(3), Toolbar, FOCUS, 3, Button),
        case("empty status bar", status(0), Toolbar, FOCUS, 0, Button),
        case("title bar", GlassTitleBar::new(area(), 36.0), TitleBar, NONE, 3, Button),
    ]
}

/// The node of the whole control, then its parts.
fn nodes(case: &Case) -> Vec<Node> {
    let parts = (0..case.parts).map(|i| case.control.access_item(i, "P").expect("a part"));
    std::iter::once(case.control.access_node("N"))
        .chain(parts)
        .collect()
}

#[test]
fn every_control_has_the_role_actions_and_parts_of_its_pattern() {
    for case in cases() {
        let name = case.name;
        let all = nodes(&case);
        let node = &all[0];
        assert_eq!(node.role(), case.role, "{name}");
        assert_eq!(node.label(), Some("N"), "{name}");
        assert_eq!(node.is_hidden(), case.hidden, "{name}");
        assert_eq!(actions_of(node), case.actions, "{name}");
        if case.parts > 0 {
            assert_eq!(node.size_of_set(), Some(case.parts), "{name}");
        }
        for (index, part) in all[1..].iter().enumerate() {
            assert_eq!(part.role(), case.part_role, "{name}");
            assert_eq!(part.label(), Some("P"), "{name}");
            assert_eq!(part.is_hidden(), case.hidden, "{name}");
            assert_eq!(part.position_in_set(), Some(index), "{name}");
            assert_eq!(part.size_of_set(), Some(case.parts), "{name}");
            let click: &[Action] = if case.hidden { NONE } else { &[Action::Click] };
            assert_eq!(actions_of(part), click, "{name}");
        }
        for index in [case.parts, case.parts + 1, usize::MAX] {
            assert!(case.control.access_item(index, "P").is_none(), "{name}");
        }
    }
}

struct Quiet;

impl TreeChangeHandler for Quiet {
    fn node_added(&mut self, _: &NodeRef) {}
    fn node_updated(&mut self, _: &NodeRef, _: &NodeRef) {}
    fn focus_moved(&mut self, _: Option<&NodeRef>, _: Option<&NodeRef>) {}
    fn node_removed(&mut self, _: &NodeRef) {}
}

#[test]
fn windows_can_press_whatever_offers_a_click() {
    let mut consumer = Tree::new(AccessTree::new("navigation").update(None), false);
    for case in cases() {
        let name = case.name;
        let mut tree = AccessTree::new("navigation");
        for (id, node) in (1..).zip(nodes(&case)) {
            let role = node.role();
            let expanded = node.is_expanded();
            let opens = node.supports_action(Action::Expand);
            let closes = node.supports_action(Action::Collapse);
            let offers = node.supports_action(Action::Click);
            assert_eq!(opens, offers && expanded == Some(false), "{name}");
            assert_eq!(closes, offers && expanded == Some(true), "{name}");
            assert!(!node.is_modal() && node.toggled().is_none(), "{name}");
            // Only tabs and tree rows may be selected: a click on the tab in
            // view does nothing, and a row can still be expanded.
            match role {
                Role::Tab | Role::TreeItem => assert!(node.is_selected().is_some(), "{name}"),
                _ => assert_eq!(node.is_selected(), None, "{name}"),
            }
            if offers {
                let select = node.is_selected() == Some(false);
                let invoke = node.is_selected().is_none() && expanded.is_none();
                assert!(
                    select || invoke || opens || closes || role == Role::Tab,
                    "{name}"
                );
            }
            tree.set(id, area(), node);
        }
        consumer.update_and_process_changes(tree.update(Some(1)), &mut Quiet);
    }
}

#[test]
fn bounds_that_are_not_finite_reach_no_node() {
    let bad = UiRect {
        x: f32::NAN,
        y: f32::INFINITY,
        width: f32::NEG_INFINITY,
        height: f32::MAX,
    };
    let mut tree = AccessTree::new("navigation");
    let controls: [Box<dyn Accessible>; 6] = [
        Box::new(GlassNavbar::from_widths(
            bad,
            &[f32::NAN],
            f32::NAN,
            usize::MAX,
        )),
        Box::new(GlassCommandBar::new(
            f32::NAN,
            f32::NAN,
            f32::NAN,
            f32::NAN,
            f32::NAN,
            0,
        )),
        Box::new(GlassCarousel::new(bad, usize::MAX)),
        Box::new(GlassFloatingToolbar::new(bad, usize::MAX, usize::MAX)),
        Box::new(GlassTreeRow::new(bad, usize::MAX, true, true)),
        Box::new(GlassTitleBar::new(bad, f32::NAN)),
    ];
    for (id, control) in (1..).zip(&controls) {
        tree.set(id, bad, control.access_node("N"));
        if let Some(part) = control.access_item(0, "P") {
            tree.set(id + 100, bad, part);
        }
        assert!(control.access_item(usize::MAX, "P").is_none());
    }
    let update = tree.update(Some(1));
    for (_, node) in &update.nodes {
        assert!(node.numeric_value().is_none());
        if let Some(r) = node.bounds() {
            assert!([r.x0, r.y0, r.x1, r.y1].iter().all(|v| v.is_finite()));
        }
    }
    let _ = Tree::new(update, false);
}

fn current(control: &dyn Accessible, count: usize) -> Vec<Option<AriaCurrent>> {
    (0..count)
        .map(|i| control.access_item(i, "P").expect("a part").aria_current())
        .collect()
}

/// `value` for part `at` of `count`, nothing for the others.
fn only(at: usize, count: usize, value: AriaCurrent) -> Vec<Option<AriaCurrent>> {
    (0..count).map(|i| (i == at).then_some(value)).collect()
}

#[test]
fn the_current_entry_follows_the_control() {
    let mut nav = navbar(3, 0);
    assert_eq!(current(&nav, 3), only(0, 3, AriaCurrent::Page));
    nav.on_key(KeyCode::End);
    assert_eq!(current(&nav, 3), only(2, 3, AriaCurrent::Page));
    nav.set_active(1);
    assert_eq!(current(&nav, 3), only(1, 3, AriaCurrent::Page));

    // The last crumb is the page shown, whatever the highlight is on.
    let mut crumbs = breadcrumb(3);
    crumbs.on_key(KeyCode::Home);
    assert_eq!(current(&crumbs, 3), only(2, 3, AriaCurrent::Page));

    let mut bar = commands(3);
    assert_eq!(current(&bar, 3), only(0, 3, AriaCurrent::True));
    bar.on_key(CommandKey::Up);
    assert_eq!(current(&bar, 3), only(2, 3, AriaCurrent::True));
    bar.on_pointer(PointerEvent::Move { x: 50.0, y: 90.0 });
    assert_eq!(current(&bar, 3), only(1, 3, AriaCurrent::True));
    assert_eq!(bar.access_node("N").active_descendant(), None);

    let mut tools = GlassFloatingToolbar::new(area(), 3, 9);
    assert_eq!(current(&tools, 3), only(2, 3, AriaCurrent::True));
    tools.select(0);
    assert_eq!(current(&tools, 3), only(0, 3, AriaCurrent::True));
}

#[test]
fn state_follows_the_control() {
    let mut pages = GlassCarousel::new(area(), 3);
    let selected = |pages: &GlassCarousel| -> Vec<bool> {
        (0..3)
            .map(|i| pages.access_item(i, "P").expect("a tab").is_selected() == Some(true))
            .collect()
    };
    assert_eq!(selected(&pages), [true, false, false]);
    pages.on_key(KeyCode::Left);
    assert_eq!(selected(&pages), [false, false, true]);
    pages.next();
    assert_eq!(selected(&pages), [true, false, false]);

    let mut row = GlassTreeRow::new(area(), 3, false, false);
    row.on_key(KeyCode::Right);
    row.set_selected(true);
    let node = row.access_node("N");
    assert_eq!(node.level(), Some(3));
    assert_eq!(node.is_expanded(), Some(true));
    assert_eq!(node.is_selected(), Some(true));
    assert_eq!(actions_of(&node), OPEN_BRANCH);

    let mut side = sidebar(SidebarMode::Compact);
    side.on_pointer(PointerEvent::Move { x: 10.0, y: 10.0 });
    assert_eq!(side.access_node("N").is_expanded(), Some(true), "hover");
    side.on_pointer(PointerEvent::Leave);
    assert_eq!(side.access_node("N").is_expanded(), Some(false));
    side.on_key(KeyCode::Right);
    assert_eq!(side.access_node("N").is_expanded(), Some(true));
    side.set_mode(SidebarMode::Hidden);
    assert!(side.access_node("N").is_hidden());
    side.on_key(KeyCode::Enter);
    assert!(!side.access_node("N").is_hidden());

    let mut bar = status(0);
    bar.push_pill(StatusSlot::Right, 40.0);
    assert_eq!(bar.access_node("N").size_of_set(), Some(1));
    assert!(bar.access_item(0, "P").is_some());
}

/// A fixed pseudo-random sequence.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        (self.0 >> 33) as usize % sides
    }

    fn key(&mut self) -> KeyCode {
        use KeyCode::{End, Enter, Escape, Home, Left, PageDown, PageUp, Right, Space};
        [
            Left, Right, Home, End, Enter, Space, Escape, PageUp, PageDown,
        ][self.roll(9)]
    }

    fn pointer(&mut self) -> PointerEvent {
        let odd = [f32::NAN, f32::INFINITY, -50.0];
        let mut at = |limit: usize| match self.roll(12) {
            0 => odd[self.roll(3)],
            _ => self.roll(limit) as f32,
        };
        let (x, y) = (at(320), at(200));
        match self.roll(4) {
            0 => PointerEvent::Down { x, y },
            1 => PointerEvent::Up { x, y },
            2 => PointerEvent::Leave,
            _ => PointerEvent::Move { x, y },
        }
    }
}

/// What the consumer of the tree and the Windows adapter allow: every offered
/// action on every node has a pattern, and no click is dropped but the one on
/// the tab in view.
fn reachable(control: &dyn Accessible, context: &str) {
    let node = control.access_node("N");
    let size = node.size_of_set().unwrap_or(0);
    let parts: Vec<Node> = (0..size.min(8))
        .map(|i| control.access_item(i, "P").expect(context))
        .collect();
    assert!(control.access_item(size, "P").is_none(), "{context}");
    let mut tree = AccessTree::new("navigation");
    for (id, node) in (1..).zip(std::iter::once(node).chain(parts)) {
        tree.set(id, area(), node);
    }
    let update = tree.update(Some(1));
    let ids: Vec<_> = update
        .nodes
        .iter()
        .skip(1)
        .map(|(id, n)| (*id, n.clone()))
        .collect();
    let consumer = Tree::new(update, false);
    let shown: Vec<NodeRef> = consumer.state().root().children().collect();
    for (_, raw) in &ids {
        assert!(!raw.is_modal() && raw.toggled().is_none(), "{context}");
        assert!(
            !(raw.role() == Role::Button && raw.is_selected().is_some()),
            "{context}"
        );
        if raw.is_hidden() {
            assert!(actions_of(raw).is_empty(), "{context}");
        }
    }
    for node in shown.iter().filter(|n| !n.data().is_hidden()) {
        let data = node.data();
        let context = format!("{context}: {:?}", data.role());
        if data.supports_action(Action::Expand) || data.supports_action(Action::Collapse) {
            assert!(node.supports_expand_collapse(), "{context}");
            assert_eq!(
                data.supports_action(Action::Expand),
                data.is_expanded() == Some(false)
            );
            assert_eq!(
                data.supports_action(Action::Collapse),
                data.is_expanded() == Some(true)
            );
        }
        if !data.supports_action(Action::Click) {
            continue;
        }
        let item = matches!(
            data.role(),
            Role::Tab | Role::TreeItem | Role::ListBoxOption
        );
        let select = item && node.is_selected() == Some(false);
        let tab_in_view = data.role() == Role::Tab && node.is_selected() == Some(true);
        assert!(
            node.is_invocable(&|_| FilterResult::Include)
                || select
                || tab_in_view
                || data.is_expanded().is_some(),
            "{context}"
        );
    }
}

/// The one part for which `is` holds.
fn the_one(control: &dyn Accessible, is: impl Fn(&Node) -> bool, context: &str) -> usize {
    let size = control.access_node("N").size_of_set().expect(context);
    let found: Vec<usize> = (0..size)
        .filter(|&i| is(&control.access_item(i, "P").expect(context)))
        .collect();
    assert_eq!(found.len(), 1, "{context}: {found:?}");
    found[0]
}

#[test]
fn nodes_agree_with_what_the_controls_report_through_any_input() {
    let current = |n: &Node| n.aria_current().is_some();
    let selected = |n: &Node| n.is_selected() == Some(true);
    let mut dice = Dice(7);
    let mut runs = 0;
    let mut reported = [0_usize; 8];
    for count in [0, 1, 2, 3, 7] {
        let mut nav = navbar(count, dice.roll(9));
        let mut crumbs = breadcrumb(count);
        let mut bar = commands(count);
        let mut pages = GlassCarousel::new(area(), count);
        let mut tools = GlassFloatingToolbar::new(area(), count, dice.roll(9));
        let mut dock = GlassDock::new(area(), count, 1.5);
        let mut pills = status(count);
        let mut row = GlassTreeRow::new(area(), count, false, false);
        let mut side = sidebar(SidebarMode::Compact);
        let title = GlassTitleBar::new(area(), 36.0);
        for step in 0..400 {
            let at = format!("count {count} step {step}");
            let key = dice.key();
            let pointer = dice.pointer();
            let index = dice.roll(10);

            let moved = if step % 2 == 0 {
                nav.on_key(key)
            } else {
                nav.on_pointer(pointer)
            };
            if let Some(i) = moved {
                assert_eq!(the_one(&nav, current, &at), i, "{at}");
                reported[0] += 1;
            }
            the_one(&nav, current, &at);

            crumbs.on_key(key);
            crumbs.on_pointer(pointer);
            if count > 0 {
                assert_eq!(the_one(&crumbs, current, &at), count - 1, "{at}");
            }

            // Running a command closes the bar: it must be the marked one.
            let marked = the_one(&bar, current, &at);
            let command = [
                CommandKey::Up,
                CommandKey::Down,
                CommandKey::Enter,
                CommandKey::Escape,
            ][dice.roll(4)];
            let was_open = !bar.access_node("N").is_hidden();
            if let Some(i) = bar.on_key(command) {
                assert_eq!(marked, i, "{at}");
                assert!(bar.access_node("N").is_hidden(), "{at}");
                reported[1] += 1;
            }
            if !was_open || command == CommandKey::Escape {
                assert!(bar.access_node("N").is_hidden(), "{at}");
            }
            if step % 6 == 5 {
                bar = commands(count);
            }
            if let Some(i) = bar.on_pointer(pointer) {
                assert_eq!(the_one(&bar, current, &at), i, "{at}");
                reported[2] += 1;
            }
            reachable(&bar, &at);

            let turned = match step % 3 {
                0 => pages.on_key(key),
                1 => pages.on_pointer(pointer),
                _ => {
                    pages.select(index);
                    Some(index.min(count.max(1) - 1))
                }
            };
            if let Some(i) = turned {
                assert_eq!(the_one(&pages, selected, &at), i, "{at}");
                reported[3] += 1;
            }

            tools.select(index);
            if index < count.max(1) {
                assert_eq!(the_one(&tools, current, &at), index, "{at}");
            }
            the_one(&tools, current, &at);

            if let Some(i) = dock.on_key(key).or(dock.on_pointer(pointer)) {
                assert!(dock.access_item(i, "P").is_some(), "{at}");
                reported[4] += 1;
            }
            if let Some(i) = pills.on_key(key).or(pills.on_pointer(pointer)) {
                assert!(pills.access_item(i, "P").is_some(), "{at}");
                reported[5] += 1;
            }

            row.set_selected(index % 2 == 0);
            if let Some(open) = row.on_key(key) {
                assert_eq!(row.access_node("N").is_expanded(), Some(open), "{at}");
                reported[6] += 1;
            }
            assert_eq!(
                row.access_node("N").is_selected(),
                Some(index % 2 == 0),
                "{at}"
            );

            // The width the sidebar settles at says what is on screen.
            side.on_key(key);
            side.on_pointer(pointer);
            if index == 0 {
                side.set_mode(SidebarMode::Hidden);
            }
            while side.step(0.05) {}
            let node = side.access_node("N");
            assert_eq!(node.is_hidden(), side.current_width() < 1.0, "{at}");
            if !node.is_hidden() {
                assert_eq!(
                    node.is_expanded(),
                    Some(side.current_width() > 130.0),
                    "{at}"
                );
                reported[7] += 1;
            }

            let controls: [&dyn Accessible; 9] = [
                &nav, &crumbs, &pages, &tools, &dock, &pills, &row, &side, &title,
            ];
            for control in controls {
                reachable(control, &at);
            }
            runs += 1;
        }
    }
    assert_eq!(runs, 2000);
    assert!(reported.iter().all(|&n| n > 20), "{reported:?}");
}

#[test]
fn a_pointer_click_on_a_caption_button_matches_its_part_order() {
    use vitrum::components::window_chrome::TitleBarEvent::{Close, MaximizeToggle, Minimize};
    let mut title = GlassTitleBar::new(area(), 36.0);
    let mut seen = Vec::new();
    for x in (180..300).step_by(2) {
        let down = PointerEvent::Down {
            x: x as f32,
            y: 20.0,
        };
        if let Some(event) = title.on_pointer(down)
            && [Minimize, MaximizeToggle, Close].contains(&event)
            && seen.last() != Some(&event)
        {
            seen.push(event);
        }
    }
    assert_eq!(seen, [Minimize, MaximizeToggle, Close]);
    assert_eq!(title.access_node("N").size_of_set(), Some(seen.len()));
}

#[test]
fn huge_counts_give_parts_only_as_far_as_windows_counts() {
    let last = i32::MAX as usize - 1;
    let controls: [Box<dyn Accessible>; 3] = [
        Box::new(commands(usize::MAX)),
        Box::new(GlassCarousel::new(area(), usize::MAX)),
        Box::new(GlassFloatingToolbar::new(area(), usize::MAX, usize::MAX)),
    ];
    for control in &controls {
        let part = control.access_item(last, "P").expect("the last part");
        assert_eq!(part.position_in_set(), Some(last));
        assert!(control.access_item(last + 1, "P").is_none());
        assert!(control.access_item(usize::MAX, "P").is_none());
        let mut tree = AccessTree::new("navigation");
        tree.set(1, area(), control.access_node("N"));
        tree.set(2, area(), part);
        let _ = Tree::new(tree.update(Some(1)), false);
    }
    for depth in [0, 1, i32::MAX as usize, usize::MAX] {
        let row = GlassTreeRow::new(area(), depth, true, false);
        assert_eq!(row.access_node("N").level(), Some(depth));
        reachable(&row, "deep row");
    }
}
