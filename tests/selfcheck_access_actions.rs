//! What screen readers are told about buttons, menus and cards.

use accesskit_consumer::{FilterResult, NodeRef, Tree, TreeChangeHandler, common_filter};
use vitrum::accesskit::{Action, HasPopup, Node, Role, Toggled};
use vitrum::components::accordion::GlassAccordion;
use vitrum::components::avatar_ring::{GlassAvatarRing, PresenceState};
use vitrum::components::button::GlassButton;
use vitrum::components::fab::GlassFab;
use vitrum::components::media_card::GlassMediaCard;
use vitrum::components::mini_player::GlassMiniPlayer;
use vitrum::components::search_pill::GlassSearchPill;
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
const BOTH: &[Action] = &[Action::Click, Action::Focus];
const CLOSED: &[Action] = &[Action::Click, Action::Focus, Action::Expand];
const OPEN: &[Action] = &[Action::Click, Action::Focus, Action::Collapse];
const SHUT_PART: &[Action] = &[Action::Click, Action::Expand];
const OPEN_PART: &[Action] = &[Action::Click, Action::Collapse];
const SLIDER: &[Action] = &[
    Action::Focus,
    Action::Increment,
    Action::Decrement,
    Action::SetValue,
];

fn area() -> UiRect {
    UiRect::new(0.0, 0.0, 300.0, 200.0)
}

struct Quiet;

impl TreeChangeHandler for Quiet {
    fn node_added(&mut self, _: &NodeRef) {}
    fn node_updated(&mut self, _: &NodeRef, _: &NodeRef) {}
    fn focus_moved(&mut self, _: Option<&NodeRef>, _: Option<&NodeRef>) {}
    fn node_removed(&mut self, _: &NodeRef) {}
}

/// Role, actions, label, no forbidden state, and a Windows pattern for each press.
fn check(node: &Node, role: Role, label: &str, actions: &[Action], context: &str) {
    assert_eq!(node.role(), role, "{context}");
    assert_eq!(node.label(), Some(label), "{context}");
    for action in ACTIONS {
        assert_eq!(
            node.supports_action(action),
            actions.contains(&action),
            "{context} {action:?}"
        );
    }
    assert!(!node.is_disabled(), "{context}");
    assert_eq!(node.is_selected(), None, "{context}");
    assert!(!node.is_modal(), "{context}");
    assert_eq!(node.value(), None, "{context}");
    let expanded = node.is_expanded();
    assert_eq!(
        node.supports_action(Action::Expand),
        expanded == Some(false),
        "{context}"
    );
    assert_eq!(
        node.supports_action(Action::Collapse),
        expanded == Some(true),
        "{context}"
    );
    for number in [
        node.numeric_value(),
        node.min_numeric_value(),
        node.max_numeric_value(),
    ]
    .into_iter()
    .flatten()
    {
        assert!(number.is_finite(), "{context}");
    }
}

/// The control's node and all its parts, which must end where it says.
fn all(control: &dyn Accessible, count: usize, context: &str) -> Vec<Node> {
    let mut nodes = vec![control.access_node("G")];
    for index in 0..count {
        let part = control.access_item(index, "P");
        nodes.push(part.unwrap_or_else(|| panic!("{context} part {index}")));
    }
    for index in [count, count + 1, i32::MAX as usize, usize::MAX] {
        assert!(
            control.access_item(index, "P").is_none(),
            "{context} {index}"
        );
    }
    let mut tree = AccessTree::new("actions");
    for (id, node) in (1..).zip(nodes.clone()) {
        tree.set(id, area(), node);
    }
    let mut consumer = Tree::new(tree.update(Some(1)), false);
    consumer.update_and_process_changes(tree.update(None), &mut Quiet);
    nodes
}

#[test]
fn button_stays_a_plain_button() {
    let mut button = GlassButton::new(area(), 8.0);
    let events = [
        PointerEvent::Move { x: 10.0, y: 10.0 },
        PointerEvent::Down { x: 10.0, y: 10.0 },
        PointerEvent::Up { x: 10.0, y: 10.0 },
        PointerEvent::Leave,
    ];
    let see = |button: &GlassButton| {
        let nodes = all(button, 0, "button");
        check(&nodes[0], Role::Button, "G", BOTH, "button");
        assert_eq!(nodes[0].toggled(), None);
        assert_eq!(nodes[0].is_expanded(), None);
    };
    see(&button);
    for event in events {
        button.on_pointer(event);
        see(&button);
    }
    button.on_key(KeyCode::Enter);
    see(&button);
    button.step(f32::NAN);
    see(&button);
}

fn see_fab(fab: &GlassFab, context: &str) {
    let (open, count) = (fab.is_expanded(), fab.action_count());
    let nodes = all(fab, count, context);
    let actions = if open { OPEN } else { CLOSED };
    check(&nodes[0], Role::Button, "G", actions, context);
    assert_eq!(nodes[0].has_popup(), Some(HasPopup::Menu), "{context}");
    assert_eq!(nodes[0].is_expanded(), Some(open), "{context}");
    assert!(!nodes[0].is_hidden(), "{context}");
    for (index, node) in nodes[1..].iter().enumerate() {
        let actions = if open { CLICK } else { NONE };
        check(node, Role::MenuItem, "P", actions, context);
        assert_eq!(node.is_hidden(), !open, "{context}");
        assert_eq!(node.position_in_set(), Some(index), "{context}");
        assert_eq!(node.size_of_set(), Some(count), "{context}");
    }
}

#[test]
fn fab_is_a_menu_button_and_hides_the_closed_menu() {
    use KeyCode::{Down, End, Enter, Escape, Home, Space, Up};
    for count in [0, 3, usize::MAX] {
        let mut fab = GlassFab::new(100.0, 400.0, 52.0, count);
        see_fab(&fab, "new");
        for key in [Enter, Up, Down, End, Home, Escape, Space, Enter] {
            fab.on_key(key);
            see_fab(&fab, "key");
        }
        for _ in 0..2 {
            fab.toggle();
            see_fab(&fab, "toggle");
            fab.on_pointer(PointerEvent::Down { x: 100.0, y: 374.0 });
            see_fab(&fab, "pointer");
        }
    }
}

fn see_search(pill: &GlassSearchPill, context: &str) {
    let open = pill.is_expanded();
    let nodes = all(pill, 0, context);
    let actions = if open { OPEN } else { CLOSED };
    check(&nodes[0], Role::Button, "G", actions, context);
    assert_eq!(nodes[0].is_expanded(), Some(open), "{context}");
    assert_eq!(nodes[0].toggled(), None, "{context}");
}

#[test]
fn search_pill_opens_and_closes() {
    let small = UiRect::new(0.0, 0.0, 40.0, 40.0);
    let mut pill = GlassSearchPill::new(small, area());
    see_search(&pill, "new");
    for open in [true, true, false] {
        pill.set_expanded(open);
        see_search(&pill, "set");
    }
    for key in [
        KeyCode::Enter,
        KeyCode::Escape,
        KeyCode::Space,
        KeyCode::Tab,
    ] {
        pill.on_key(key);
        see_search(&pill, "key");
    }
    pill.on_pointer(PointerEvent::Down { x: 900.0, y: 900.0 });
    see_search(&pill, "outside");
}

fn see_accordion(accordion: &GlassAccordion, count: usize) {
    let nodes = all(accordion, count, "accordion");
    check(&nodes[0], Role::Group, "G", FOCUS, "accordion");
    assert_eq!(nodes[0].size_of_set(), Some(count));
    for (index, node) in nodes[1..].iter().enumerate() {
        let open = accordion.is_expanded(index).expect("section");
        let actions = if open { OPEN_PART } else { SHUT_PART };
        check(node, Role::Button, "P", actions, "section");
        assert_eq!(node.is_expanded(), Some(open), "section {index}");
        assert_eq!(node.toggled(), None);
        assert_eq!(node.position_in_set(), Some(index));
        assert_eq!(node.size_of_set(), Some(count));
    }
}

#[test]
fn accordion_is_a_group_of_expandable_buttons() {
    use KeyCode::{Down, End, Enter, Home, Space, Up};
    for (count, multiple) in [(0, false), (1, true), (3, false), (3, true)] {
        let specs = vec![(40.0, 80.0); count];
        let mut accordion = GlassAccordion::new(0.0, 0.0, 300.0, 8.0, multiple, &specs);
        see_accordion(&accordion, count);
        for key in [Enter, Down, Space, End, Enter, Up, Home, Space] {
            accordion.on_key(key);
            see_accordion(&accordion, count);
        }
        accordion.toggle(usize::MAX);
        accordion.on_pointer(PointerEvent::Down { x: 20.0, y: 20.0 });
        see_accordion(&accordion, count);
    }
}

fn see_play(node: &Node, playing: bool) {
    check(node, Role::Button, "P", CLICK, "play");
    assert_eq!(node.toggled(), Some(Toggled::from(playing)));
    assert_eq!(node.is_expanded(), None);
}

fn see_bar(node: &Node, role: Role, actions: &[Action], progress: f64) {
    check(node, role, "P", actions, "bar");
    assert_eq!(node.numeric_value(), Some(progress));
    assert_eq!(node.min_numeric_value(), Some(0.0));
    assert_eq!(node.max_numeric_value(), Some(1.0));
}

fn see_card(card: &GlassMediaCard) {
    let nodes = all(card, 2, "card");
    check(&nodes[0], Role::Group, "G", FOCUS, "card");
    assert_eq!(nodes[0].size_of_set(), Some(2));
    see_play(&nodes[1], card.is_playing());
    let progress = f64::from(card.progress());
    see_bar(&nodes[2], Role::Slider, SLIDER, progress);
    assert_eq!(nodes[2].numeric_value_step(), Some(0.01));
}

#[test]
fn media_card_has_a_play_button_and_a_slider() {
    use KeyCode::{End, Enter, Home, PageUp, Right, Space};
    let mut card = GlassMediaCard::new(area());
    see_card(&card);
    for key in [Space, Right, End, Enter, Home, PageUp] {
        card.on_key(key);
        see_card(&card);
    }
    // On the play button, then on the scrubber.
    for (x, y) in [(36.0, 164.0), (200.0, 164.0)] {
        card.on_pointer(PointerEvent::Down { x, y });
        card.on_pointer(PointerEvent::Up { x, y });
        see_card(&card);
    }
}

#[test]
fn mini_player_has_a_play_button_and_a_finite_progress_bar() {
    let given = [
        0.0,
        0.5,
        1.0,
        2.0,
        -1.0,
        f32::INFINITY,
        f32::NEG_INFINITY,
        f32::NAN,
    ];
    for progress in given {
        let mut player = GlassMiniPlayer::new(area(), false, progress);
        // What the player keeps of a number that is none is its own business.
        let kept = f64::from(player.progress());
        let shown = if kept.is_finite() { kept } else { 0.0 };
        for _ in 0..3 {
            let nodes = all(&player, 2, "mini");
            check(&nodes[0], Role::Group, "G", NONE, "mini");
            assert_eq!(nodes[0].size_of_set(), Some(2));
            see_play(&nodes[1], player.is_playing());
            see_bar(&nodes[2], Role::ProgressIndicator, NONE, shown);
            player.toggle_play();
        }
    }
}

#[test]
fn avatar_ring_is_a_button_that_tells_the_presence() {
    let mut ring = GlassAvatarRing::new(50.0, 50.0, 20.0);
    let cases = [
        (PresenceState::Online, "Online"),
        (PresenceState::Away, "Away"),
        (PresenceState::Busy, "Busy"),
        (PresenceState::Offline, "Offline"),
    ];
    for (presence, text) in cases {
        ring.set_presence(presence);
        ring.on_key(KeyCode::Enter);
        let nodes = all(&ring, 0, text);
        check(&nodes[0], Role::Button, "G", BOTH, text);
        assert_eq!(nodes[0].description(), Some(text));
        assert_eq!(nodes[0].toggled(), None);
        assert_eq!(nodes[0].is_expanded(), None);
    }
}

/// Asks the consumer what Windows asks: can each press be used, and which parts
/// does a screen reader see at all?
fn windows_view(control: &dyn Accessible, context: &str) -> usize {
    let mut tree = AccessTree::new("actions");
    tree.set(1, area(), control.access_node(context));
    for (id, index) in (2..).zip((0..).take_while(|&i| control.access_item(i, "").is_some())) {
        let part = control.access_item(index, "né \u{1F600}").expect("part");
        tree.set(id, area(), part);
    }
    let consumer = Tree::new(tree.update(None), false);
    let filter = |_: &NodeRef| FilterResult::Include;
    let mut seen = 0;
    for node in consumer.state().root().children() {
        seen += usize::from(common_filter(&node) == FilterResult::Include);
        if node.supports_action(Action::Click, &filter) {
            assert!(
                node.is_invocable(&filter)
                    || node.supports_toggle()
                    || node.supports_expand_collapse(),
                "{context}"
            );
        }
        if node.supports_action(Action::Expand, &filter)
            || node.supports_action(Action::Collapse, &filter)
        {
            assert!(node.supports_expand_collapse(), "{context}");
        }
    }
    seen
}

/// Every run of three keys on hostile and plain bounds, with a pointer between.
#[test]
fn any_bounds_and_keys_leave_every_control_pressable() {
    use KeyCode::{Down, End, Enter, Escape, Home, Left, PageUp, Right, Space, Tab, Up};
    let keys = [
        Down, End, Enter, Escape, Home, Left, PageUp, Right, Space, Tab, Up,
    ];
    let odd = [0.0, 300.0, -50.0, f32::NAN, f32::INFINITY, f32::MAX];
    let mut runs = 0;
    for v in odd {
        for bounds in [UiRect::new(v, 0.0, 300.0, 200.0), UiRect::new(0.0, v, v, v)] {
            for &a in &keys {
                let mut button = GlassButton::new(bounds, v);
                let mut fab = GlassFab::new(v, v, v, 3);
                let mut pill = GlassSearchPill::new(bounds, bounds);
                let specs = [(v, v); 3];
                let mut accordion = GlassAccordion::new(v, v, v, v, true, &specs);
                let mut card = GlassMediaCard::new(bounds);
                let mut ring = GlassAvatarRing::new(v, v, v);
                let player = GlassMiniPlayer::new(bounds, true, v);
                for key in [a, Enter, a, Down, Space, a] {
                    button.on_key(key);
                    fab.on_key(key);
                    pill.on_key(key);
                    accordion.on_key(key);
                    card.on_key(key);
                    ring.on_key(key);
                    let down = PointerEvent::Down { x: v, y: 20.0 };
                    card.on_pointer(down);
                    accordion.on_pointer(down);
                    fab.step(v);
                    card.step(v);
                    let shown = fab.is_expanded();
                    assert_eq!(windows_view(&button, "button"), 1);
                    let items = if shown { 4 } else { 1 };
                    assert_eq!(windows_view(&fab, "fab"), items);
                    assert_eq!(windows_view(&pill, "pill"), 1);
                    assert_eq!(windows_view(&accordion, "accordion"), 4);
                    assert_eq!(windows_view(&card, "card"), 3);
                    assert_eq!(windows_view(&ring, "ring"), 1);
                    assert_eq!(windows_view(&player, "player"), 3);
                    see_fab(&fab, "fab");
                    see_accordion(&accordion, 3);
                    see_search(&pill, "pill");
                    for node in all(&card, 2, "card") {
                        assert!(node.numeric_value().is_none_or(f64::is_finite));
                    }
                    runs += 1;
                }
            }
        }
    }
    assert_eq!(runs, 6 * 2 * 11 * 6);
}

/// What the doc comment of the media card tells the app to do for `SetValue`.
#[test]
fn the_app_can_bring_the_scrubber_to_any_hundredth() {
    let value = |card: &GlassMediaCard| {
        let node = card.access_item(1, "P").expect("scrubber");
        node.numeric_value().expect("value")
    };
    let mut card = GlassMediaCard::new(area());
    for target in 0..=100 {
        card.on_key(KeyCode::Home);
        for _ in 0..target {
            card.on_key(KeyCode::Right);
        }
        let wanted = f64::from(target) / 100.0;
        assert!((value(&card) - wanted).abs() < 0.005, "up to {target}");
    }
    for target in (0..100).rev() {
        card.on_key(KeyCode::Left);
        let wanted = f64::from(target) / 100.0;
        assert!((value(&card) - wanted).abs() < 0.005, "down to {target}");
    }
    // Why the comment names no other arrows.
    for key in [KeyCode::Up, KeyCode::Down] {
        card.on_key(KeyCode::Home);
        card.on_key(KeyCode::Right);
        let before = value(&card);
        card.on_key(key);
        assert!((value(&card) - before).abs() < f64::EPSILON, "{key:?}");
    }
}

/// What the doc comment of the search pill says about a `Click` while open.
#[test]
fn a_click_on_the_open_search_pill_changes_nothing() {
    let small = UiRect::new(0.0, 0.0, 40.0, 40.0);
    let mut pill = GlassSearchPill::new(small, area());
    pill.set_expanded(true);
    for _ in 0..300 {
        pill.step(0.016);
    }
    let before = pill.access_node("G");
    pill.on_key(KeyCode::Enter);
    pill.on_pointer(PointerEvent::Down { x: 150.0, y: 100.0 });
    assert_eq!(pill.access_node("G"), before);
}
