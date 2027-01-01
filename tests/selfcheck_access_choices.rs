//! Nodes of the controls with a choice, against the ARIA Authoring Practices.
//!
//! Sources of the roles: "Checkbox", "Switch", "Radio Group" (radio, a switch
//! of more than two options, a single-select chip group, color swatch), "Tabs"
//! (segmented, strip and sheet tabs), "Combobox" with a "Listbox" popup
//! (select) and "Button" (calendar pill, the toggle button). A multi-select chip
//! group is a "Button" toggle group. Pagination has no APG pattern: a
//! navigation landmark of buttons. Tag input takes the ARIA `list` role.

use accesskit_consumer::{NodeRef, Tree, TreeChangeHandler};
use vitrum::accesskit::{Action, AriaCurrent, Node, Role, Toggled};
use vitrum::components::calendar_pill::GlassCalendarPill;
use vitrum::components::checkbox::GlassCheckbox;
use vitrum::components::chip::GlassChipGroup;
use vitrum::components::color_swatch::GlassColorSwatch;
use vitrum::components::pagination::GlassPagination;
use vitrum::components::radio_group::GlassRadioGroup;
use vitrum::components::select::GlassSelect;
use vitrum::components::sheet_tabs::GlassSheetTabs;
use vitrum::components::switch::GlassSwitch;
use vitrum::components::tab_strip::GlassTabStrip;
use vitrum::components::tabs::GlassSegmentedTabs;
use vitrum::components::tag_input::GlassTagInput;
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

trait Subject: Accessible {
    /// What a key, or for a control without keys the app, does to the control.
    fn key(&mut self, key: KeyCode);
    /// The parts that are on, from the control's own getters.
    fn on(&self) -> Vec<usize>;
    /// Toggled, expanded and value of the control's node, from its getters.
    fn state(&self) -> State {
        (None, None, None)
    }
}

type State = (Option<bool>, Option<bool>, Option<String>);

macro_rules! subject {
    ($control:ty, |$c:ident, $key:ident| $act:expr, $on:expr $(, $state:expr)?) => {
        impl Subject for $control {
            fn key(&mut self, $key: KeyCode) {
                let $c = self;
                let _ = $act;
            }

            #[allow(unused_variables)]
            fn on(&self) -> Vec<usize> {
                let $c = self;
                $on
            }

            $(fn state(&self) -> State {
                let $c = self;
                $state
            })?
        }
    };
}

subject!(
    GlassCheckbox,
    |c, key| c.on_key(key),
    vec![],
    (Some(c.is_checked()), None, None)
);
subject!(
    GlassSwitch,
    |c, key| c.on_key(key),
    if c.option_count() > 2 {
        vec![c.selected()]
    } else {
        vec![]
    },
    ((c.option_count() == 2).then(|| c.is_checked()), None, None)
);
subject!(GlassRadioGroup, |c, key| c.on_key(key), vec![c.selected()]);
subject!(
    GlassSegmentedTabs,
    |c, key| c.on_key(key),
    vec![c.selected()]
);
subject!(GlassTabStrip, |c, key| c.on_key(key), vec![c.state().1]);
subject!(GlassSheetTabs, |c, key| c.on_key(key), vec![c.active()]);
subject!(
    GlassChipGroup,
    |c, key| c.on_key(key),
    (0..c.count())
        .filter(|&i| c.is_selected(i) == Some(true))
        .collect()
);
subject!(
    GlassSelect,
    |c, key| c.on_key(key),
    vec![c.selected()],
    (None, Some(c.is_open()), Some(c.selected_label().to_owned()))
);
subject!(
    GlassColorSwatch,
    |c, key| c.on_key(key),
    vec![c.selected().0]
);
subject!(
    GlassPagination,
    |c, key| c.on_key(key),
    (c.current()..c.pages().min(c.current().saturating_add(c.visible_span())))
        .take(64)
        .collect()
);
subject!(
    GlassTagInput,
    |c, key| match key {
        KeyCode::Delete => c.remove_tag(0),
        KeyCode::Char(ch) => c.add_tag(&ch.to_string()),
        _ => {}
    },
    vec![]
);
subject!(
    GlassCalendarPill,
    |c, key| if key == KeyCode::Space {
        c.toggle()
    },
    vec![],
    (Some(c.state().2), None, None)
);

/// What a part says when it is on or off.
#[derive(Clone, Copy, PartialEq)]
enum Mark {
    Toggled,
    Selected,
    /// Marked as the current page: neither toggled nor selected.
    Current,
    Plain,
}

struct Case {
    name: &'static str,
    control: Box<dyn Subject>,
    role: Role,
    actions: &'static [Action],
    /// Role, mark and actions of each part; `None` for a control without parts.
    part: Option<(Role, Mark, &'static [Action])>,
    /// Number of parts before and after `keys`.
    parts: [usize; 2],
    keys: &'static [KeyCode],
    /// Toggled, expanded and value before and after `keys`.
    state: [(Option<bool>, Option<bool>, Option<&'static str>); 2],
    /// Parts that are on before and after `keys`.
    on: [&'static [usize]; 2],
}

const PLAIN: (Option<bool>, Option<bool>, Option<&str>) = (None, None, None);

fn area() -> UiRect {
    UiRect::new(0.0, 0.0, 300.0, 40.0)
}

fn chips(multi: bool, count: usize) -> GlassChipGroup {
    GlassChipGroup::new(0.0, 0.0, 30.0, 8.0, &vec![64.0; count], multi)
}

fn words(all: &[&str]) -> Vec<String> {
    all.iter().map(|&word| word.to_owned()).collect()
}

fn cases() -> Vec<Case> {
    use KeyCode::{Char, Delete, Down, End, Enter, Left, Right, Space};
    let radio = Some((Role::RadioButton, Mark::Toggled, CLICK));
    let tab = Some((Role::Tab, Mark::Selected, CLICK));
    macro_rules! case {
        ($name:literal, $control:expr, $role:ident, $actions:expr, $part:expr,
         $parts:expr, $keys:expr, $state:expr, $on:expr) => {
            Case {
                name: $name,
                control: Box::new($control),
                role: Role::$role,
                actions: $actions,
                part: $part,
                parts: $parts,
                keys: &$keys,
                state: $state,
                on: $on,
            }
        };
    }
    let checked = |a, b| [(Some(a), None, None), (Some(b), None, None)];
    let mut pages = GlassPagination::new(area(), 5, 1);
    pages.set_visible_span(2);
    vec![
        case!(
            "checkbox",
            GlassCheckbox::new(area(), false),
            CheckBox,
            BOTH,
            None,
            [0, 0],
            [Space],
            checked(false, true),
            [&[], &[]]
        ),
        case!(
            "switch",
            GlassSwitch::new(area(), true),
            Switch,
            BOTH,
            None,
            [0, 0],
            [Space],
            checked(true, false),
            [&[], &[]]
        ),
        case!(
            "switch of 3",
            GlassSwitch::multi(area(), 3, 0),
            RadioGroup,
            FOCUS,
            radio,
            [3, 3],
            [End],
            [PLAIN; 2],
            [&[0], &[2]]
        ),
        case!(
            "radio",
            GlassRadioGroup::new(area(), 3, 0),
            RadioGroup,
            FOCUS,
            radio,
            [3, 3],
            [Down],
            [PLAIN; 2],
            [&[0], &[1]]
        ),
        case!(
            "segmented",
            GlassSegmentedTabs::new(area(), 4, 0),
            TabList,
            FOCUS,
            tab,
            [4, 4],
            [Left],
            [PLAIN; 2],
            [&[0], &[3]]
        ),
        case!(
            "tab strip",
            GlassTabStrip::new(area(), 3, 120.0),
            TabList,
            FOCUS,
            tab,
            [3, 2],
            [End, Delete],
            [PLAIN; 2],
            [&[0], &[1]]
        ),
        case!(
            "sheet tabs",
            GlassSheetTabs::new(area(), 36.0, 6.0, 3),
            TabList,
            FOCUS,
            tab,
            [3, 3],
            [Down],
            [PLAIN; 2],
            [&[0], &[1]]
        ),
        case!(
            "chips, many",
            chips(true, 3),
            Group,
            FOCUS,
            Some((Role::Button, Mark::Toggled, CLICK)),
            [3, 3],
            [Space, Right, Enter],
            [PLAIN; 2],
            [&[], &[0, 1]]
        ),
        case!(
            "chips, one",
            chips(false, 3),
            RadioGroup,
            FOCUS,
            radio,
            [3, 3],
            [Space, End, Enter],
            [PLAIN; 2],
            [&[], &[2]]
        ),
        case!(
            "select",
            GlassSelect::new(area(), words(&["Red", "Red", "Blue"]), 0),
            ComboBox,
            BOTH,
            Some((Role::ListBoxOption, Mark::Selected, CLICK)),
            [3, 3],
            [Enter, Down],
            [
                (None, Some(false), Some("Red")),
                (None, Some(true), Some("Red"))
            ],
            [&[0], &[1]]
        ),
        case!(
            "swatch",
            GlassColorSwatch::new([0.0, 0.0], 28.0, 10.0, vec![[0.5; 3]; 4]),
            RadioGroup,
            FOCUS,
            radio,
            [4, 4],
            [Right],
            [PLAIN; 2],
            [&[0], &[1]]
        ),
        case!(
            "pagination",
            pages,
            Navigation,
            FOCUS,
            Some((Role::Button, Mark::Current, CLICK)),
            [5, 5],
            [Right],
            [PLAIN; 2],
            [&[1, 2], &[2, 3]]
        ),
        case!(
            "tag input",
            GlassTagInput::new(area(), words(&["a", "b"])),
            List,
            NONE,
            Some((Role::ListItem, Mark::Plain, NONE)),
            [2, 3],
            [Char('c')],
            [PLAIN; 2],
            [&[], &[]]
        ),
        case!(
            "calendar pill",
            GlassCalendarPill::new(area(), "Mon", 7, false),
            Button,
            CLICK,
            None,
            [0, 0],
            [Space],
            checked(false, true),
            [&[], &[]]
        ),
    ]
}

struct Quiet;

impl TreeChangeHandler for Quiet {
    fn node_added(&mut self, _: &NodeRef) {}
    fn node_updated(&mut self, _: &NodeRef, _: &NodeRef) {}
    fn focus_moved(&mut self, _: Option<&NodeRef>, _: Option<&NodeRef>) {}
    fn node_removed(&mut self, _: &NodeRef) {}
}

fn check(node: &Node, role: Role, label: &str, actions: &[Action], context: &str) {
    assert_eq!(node.role(), role, "{context}");
    assert_eq!(node.label(), Some(label), "{context}");
    assert!(!node.is_hidden() && !node.is_disabled(), "{context}");
    assert_eq!(node.numeric_value(), None, "{context}");
    for action in ACTIONS {
        assert_eq!(
            node.supports_action(action),
            actions.contains(&action),
            "{context} {action:?}"
        );
    }
}

/// The group and the parts of a control, checked and put into a tree.
fn nodes(case: &Case, step: usize) -> Vec<Node> {
    let name = case.name;
    let group = case.control.access_node("Group");
    let (toggled, expanded, value) = case.state[step];
    let mut actions = case.actions.to_vec();
    actions.extend(expanded.map(|open| {
        if open {
            Action::Collapse
        } else {
            Action::Expand
        }
    }));
    check(&group, case.role, "Group", &actions, name);
    assert_eq!(group.toggled(), toggled.map(Toggled::from), "{name} {step}");
    assert_eq!(group.is_expanded(), expanded, "{name} {step}");
    assert_eq!(group.value(), value, "{name} {step}");
    assert_eq!(group.is_selected(), None, "{name}");
    let size = case.parts[step];
    assert_eq!(
        group.size_of_set(),
        case.part.map(|_| size),
        "{name} {step}"
    );

    let mut all = vec![group];
    let mut on = Vec::new();
    for index in 0..size {
        let part = case.control.access_item(index, "Part").expect(name);
        let (role, mark, actions) = case.part.expect(name);
        check(&part, role, "Part", actions, name);
        assert_eq!(part.position_in_set(), Some(index), "{name}");
        assert_eq!(part.size_of_set(), Some(size), "{name}");
        let (toggled, selected) = (part.toggled(), part.is_selected());
        match mark {
            Mark::Toggled => assert!(toggled.is_some() && selected.is_none(), "{name}"),
            Mark::Selected => assert!(toggled.is_none() && selected.is_some(), "{name}"),
            Mark::Current | Mark::Plain => {
                assert!(toggled.is_none() && selected.is_none(), "{name}");
            }
        }
        if mark != Mark::Current {
            assert_eq!(part.aria_current(), None, "{name}");
        }
        if is_on(&part) {
            on.push(index);
        }
        all.push(part);
    }
    assert_eq!(on, case.on[step], "{name} {step}");
    for index in [size, size + 1, usize::MAX] {
        assert!(
            case.control.access_item(index, "Part").is_none(),
            "{name} {index}"
        );
    }
    all
}

fn tree_of(nodes: Vec<Node>) -> AccessTree {
    let mut tree = AccessTree::new("choices");
    for (id, node) in (1..).zip(nodes) {
        tree.set(id, area(), node);
    }
    tree
}

#[test]
fn every_control_describes_itself_and_its_parts_and_follows_its_keys() {
    for mut case in cases() {
        let mut consumer = Tree::new(tree_of(nodes(&case, 0)).update(Some(1)), false);
        for &key in case.keys {
            case.control.key(key);
        }
        let update = tree_of(nodes(&case, 1)).update(Some(1));
        consumer.update_and_process_changes(update, &mut Quiet);
    }
}

/// Every key, one after the other: the nodes stay true to the getters.
#[test]
fn the_parts_follow_any_key() {
    use KeyCode::{
        Char, Delete, Down, End, Enter, Escape, Home, Left, PageDown, PageUp, Right, Space, Up,
    };
    let keys = [
        Right,
        Right,
        Right,
        Right,
        Right,
        Down,
        Space,
        Left,
        Up,
        Enter,
        Home,
        Space,
        PageUp,
        PageDown,
        End,
        Down,
        Enter,
        Char('b'),
        Down,
        Escape,
        Delete,
        Delete,
        Delete,
        Delete,
        Space,
        Right,
        Enter,
    ];
    for mut case in cases() {
        let mut consumer = Tree::new(tree_of(vec![]).update(None), false);
        for key in keys {
            case.control.key(key);
            let control = &case.control;
            let group = control.access_node("after");
            let (toggled, expanded, value) = control.state();
            assert_eq!(
                group.toggled(),
                toggled.map(Toggled::from),
                "{} {key:?}",
                case.name
            );
            assert_eq!(group.is_expanded(), expanded, "{} {key:?}", case.name);
            assert_eq!(group.value(), value.as_deref(), "{} {key:?}", case.name);
            let size = group.size_of_set().unwrap_or(0);
            let parts: Vec<Node> = (0..size)
                .map(|i| control.access_item(i, "").expect(case.name))
                .collect();
            let on: Vec<usize> = (0..size).filter(|&i| is_on(&parts[i])).collect();
            assert_eq!(on, control.on(), "{} {key:?}", case.name);
            assert!(
                control.access_item(size, "").is_none(),
                "{} {key:?}",
                case.name
            );
            let update = tree_of(std::iter::once(group).chain(parts).collect()).update(Some(1));
            consumer.update_and_process_changes(update, &mut Quiet);
        }
    }
}

#[test]
fn empty_and_extreme_controls_stay_sound() {
    let nan = UiRect {
        x: f32::NAN,
        y: f32::INFINITY,
        width: f32::NAN,
        height: -f32::MAX,
    };
    let mut huge = GlassPagination::new(nan, usize::MAX, usize::MAX);
    huge.set_visible_span(usize::MAX);
    let empty: [&dyn Accessible; 2] = [&chips(false, 0), &GlassTagInput::new(nan, vec![])];
    for control in empty {
        assert_eq!(control.access_node("").size_of_set(), Some(0));
        for index in [0, 1, usize::MAX] {
            assert!(control.access_item(index, "").is_none());
        }
    }
    let controls: [&dyn Accessible; 9] = [
        &GlassCheckbox::new(nan, true),
        &GlassSwitch::multi(nan, usize::MAX, usize::MAX),
        &GlassRadioGroup::new(nan, usize::MAX, usize::MAX),
        &GlassSegmentedTabs::new(nan, 0, usize::MAX),
        &GlassSheetTabs::new(nan, f32::NAN, f32::NAN, usize::MAX),
        &GlassSelect::new(nan, vec![], usize::MAX),
        &GlassColorSwatch::new([f32::NAN; 2], f32::NAN, f32::NAN, vec![]),
        &huge,
        &GlassTagInput::new(nan, words(&["", ""])),
    ];
    for control in controls {
        for label in ["", "\u{97f3} \u{1f50a}\r\n"] {
            let mut all = vec![control.access_node(label)];
            // Windows counts a position from 1 in an `i32`.
            for index in [
                0,
                1,
                i32::MAX as usize - 1,
                i32::MAX as usize,
                usize::MAX - 1,
            ] {
                if let Some(part) = control.access_item(index, label) {
                    assert_eq!(part.label(), Some(label));
                    assert!(part.position_in_set() < Some(i32::MAX as usize));
                    all.push(part);
                }
            }
            let _ = Tree::new(tree_of(all).update(Some(1)), false);
        }
    }
}

/// A part of a group is a different thing from a control without parts.
#[test]
fn controls_without_parts_have_none() {
    let controls: [&dyn Accessible; 3] = [
        &GlassCheckbox::new(area(), true),
        &GlassSwitch::new(area(), true),
        &GlassCalendarPill::new(area(), "Mon", 7, true),
    ];
    for control in controls {
        for index in [0, 1, 2, usize::MAX] {
            assert!(control.access_item(index, "Part").is_none());
        }
    }
}

/// Every input a control takes beside its keys, so that random ones can be
/// thrown at it.
trait Poke: Accessible {
    fn poke(&mut self, what: usize, n: usize, event: PointerEvent);
    /// Fewest and most parts that may be on, by the rule of its pattern.
    fn may_be_on(&self, size: usize) -> [usize; 2];
}

macro_rules! poke {
    ($control:ty, |$c:ident, $what:ident, $n:ident, $event:ident| $act:block, $rule:expr) => {
        impl Poke for $control {
            #[allow(unused_variables)]
            fn poke(&mut self, $what: usize, $n: usize, $event: PointerEvent) {
                let $c = self;
                $act
            }

            #[allow(unused_variables)]
            fn may_be_on(&self, size: usize) -> [usize; 2] {
                let $c = self;
                $rule(size)
            }
        }
    };
}

fn one(_: usize) -> [usize; 2] {
    [1, 1]
}

fn none(_: usize) -> [usize; 2] {
    [0, 0]
}

poke!(
    GlassCheckbox,
    |c, what, n, event| {
        let _ = c.on_pointer(event);
        let _ = c.on_key(KeyCode::Space);
    },
    none
);
poke!(
    GlassSwitch,
    |c, what, n, event| {
        match what {
            0 => c.set_option_count(n),
            1 => c.select(n),
            2 => {
                let _ = c.on_pointer_multi(event);
            }
            3 => {
                let _ = c.on_scroll(n as f32 - 3.0);
            }
            4 => c.set_checked(n % 2 == 0),
            _ => {
                let _ = c.on_pointer(event);
            }
        }
    },
    |size| if c.option_count() > 2 {
        [1, 1]
    } else {
        none(size)
    }
);
poke!(GlassRadioGroup, |c, what, n, event| { c.select(n) }, one);
poke!(
    GlassSegmentedTabs,
    |c, what, n, event| {
        if what == 0 {
            c.select(n);
        } else {
            let _ = c.on_pointer(event);
        }
    },
    one
);
poke!(
    GlassTabStrip,
    |c, what, n, event| {
        match what {
            0 => {
                c.add_tab();
            }
            1 => {
                c.close_tab(n);
            }
            _ => {
                let _ = c.on_pointer(event);
            }
        }
    },
    one
);
poke!(
    GlassSheetTabs,
    |c, what, n, event| {
        if what == 0 {
            c.select(n);
        } else {
            let _ = c.on_pointer(event);
        }
    },
    one
);
poke!(
    GlassChipGroup,
    |c, what, n, event| {
        if what == 0 {
            c.toggle(n);
        } else {
            let _ = c.on_pointer(event);
        }
    },
    |size| if c.multi_select() { [0, size] } else { [0, 1] }
);
poke!(
    GlassSelect,
    |c, what, n, event| {
        if what == 0 {
            c.select(n);
        } else {
            c.toggle_open();
        }
    },
    one
);
poke!(
    GlassColorSwatch,
    |c, what, n, event| {
        if what == 0 {
            c.select(n);
        } else {
            let _ = c.on_pointer(event);
        }
    },
    one
);
poke!(
    GlassPagination,
    |c, what, n, event| {
        match what {
            0 => c.set_pages(n),
            1 => c.set_visible_span(n),
            2 => c.go_to(n),
            3 => c.scroll_by(n as f32 - 3.5),
            4 => c.set_progress(n as f32 / 7.0),
            _ => {
                let _ = c.on_pointer(event);
            }
        }
    },
    |_| [c.visible_span(); 2]
);
poke!(
    GlassTagInput,
    |c, what, n, event| {
        if what < 3 {
            c.add_tag(["", " ", "a", "a ", "\u{97f3}", "b\r\n", "c", "d"][n % 8]);
        } else {
            c.remove_tag(n);
        }
    },
    none
);
poke!(GlassCalendarPill, |c, what, n, event| { c.toggle() }, none);

fn everything(n: usize, at: usize, multi: bool) -> Vec<Box<dyn Poke>> {
    let tags = vec!["x".to_owned(); n.min(2)];
    vec![
        Box::new(GlassCheckbox::new(area(), multi)),
        Box::new(GlassSwitch::multi(area(), n, at)),
        Box::new(GlassRadioGroup::new(area(), n, at)),
        Box::new(GlassSegmentedTabs::new(area(), n, at)),
        Box::new(GlassTabStrip::new(area(), n, 90.0)),
        Box::new(GlassSheetTabs::new(area(), 36.0, 6.0, n)),
        Box::new(chips(multi, n)),
        Box::new(GlassSelect::new(area(), vec!["Same".to_owned(); n], at)),
        Box::new(GlassColorSwatch::new(
            [0.0, 0.0],
            28.0,
            10.0,
            vec![[0.5; 3]; n],
        )),
        Box::new(GlassPagination::new(area(), n, at)),
        Box::new(GlassTagInput::new(area(), tags)),
        Box::new(GlassCalendarPill::new(area(), "", 0, multi)),
    ]
}

fn parts_of(control: &dyn Poke, label: &str) -> Vec<Node> {
    (0..)
        .map_while(|index| control.access_item(index, label))
        .take(100)
        .collect()
}

fn is_on(node: &Node) -> bool {
    node.is_selected() == Some(true)
        || node.toggled() == Some(Toggled::True)
        || node.aria_current() == Some(AriaCurrent::Page)
}

/// Long random runs of everything an app and a pointer can do; the rules of the
/// patterns hold after every single input.
#[test]
fn random_inputs_keep_every_pattern() {
    let mut seed = 0x9e37_79b9_7f4a_7c15_u64;
    let mut pick = move |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % n as u64) as usize
    };
    let mut checked = 0;
    for round in 0..200 {
        let (n, at) = (pick(8), pick(10));
        for mut control in everything(n, at, round % 2 == 0) {
            let mut consumer = Tree::new(tree_of(vec![]).update(None), false);
            for _ in 0..30 {
                let x = [-5.0, 3.0, 40.0, 150.0, 295.0, 900.0, f32::NAN][pick(7)];
                let y = [0.0, 14.0, 20.0, 60.0, f32::INFINITY][pick(5)];
                let event = match pick(4) {
                    0 => PointerEvent::Down { x, y },
                    1 => PointerEvent::Move { x, y },
                    2 => PointerEvent::Up { x, y },
                    _ => PointerEvent::Leave,
                };
                control.poke(pick(6), pick(9), event);
                let group = control.access_node("G");
                let parts = parts_of(control.as_ref(), "P");
                let context = format!("{:?} {n} {at} round {round}", group.role());
                assert_eq!(group.label(), Some("G"), "{context}");
                // A switch of two says on or off and has no parts.
                let size = group.size_of_set().unwrap_or(0);
                assert_eq!(parts.len(), size, "{context}");
                let on: Vec<usize> = (0..size).filter(|&i| is_on(&parts[i])).collect();
                let [fewest, most] = control.may_be_on(size);
                assert!((fewest..=most).contains(&on.len()), "{context}: {on:?}");
                assert!(on.windows(2).all(|w| w[0] < w[1]), "{context}");
                if group.role() == Role::Navigation {
                    assert!(on.windows(2).all(|w| w[0] + 1 == w[1]), "{context}");
                }
                for (index, part) in parts.iter().enumerate() {
                    assert_eq!(part.label(), Some("P"), "{context}");
                    assert_eq!(part.position_in_set(), Some(index), "{context}");
                    assert_eq!(part.size_of_set(), Some(size), "{context}");
                }
                let update = tree_of(std::iter::once(group).chain(parts).collect()).update(Some(1));
                consumer.update_and_process_changes(update, &mut Quiet);
                checked += 1;
            }
        }
    }
    assert_eq!(checked, 200 * 12 * 30);
}

/// accesskit_windows 0.35.3 gives UI Automation a way to press a node only when
/// it is a toggle (`Toggle`), a selection item (`Select`: a radio button with a
/// toggled state, or a tab, option or list item with a selected state) or
/// invocable (no toggled, selected or expanded state). A node with an expanded
/// state has `ExpandCollapse`, which sends `Expand` when closed and `Collapse`
/// when open; that pair is what stands for a click on it.
#[test]
fn windows_can_press_whatever_offers_a_click() {
    let mut clickable = 0;
    let mut expandable = [0; 2];
    for mut control in everything(3, 1, false)
        .into_iter()
        .chain(everything(4, 0, true))
    {
        // As made, then after a second call, which opens a select.
        for _ in 0..2 {
            let group = control.access_node("G");
            for node in std::iter::once(group).chain(parts_of(control.as_ref(), "P")) {
                let expanded = node.is_expanded();
                let role = node.role();
                let opens = node.supports_action(Action::Expand);
                let closes = node.supports_action(Action::Collapse);
                assert_eq!(opens, expanded == Some(false), "{role:?}");
                assert_eq!(closes, expanded == Some(true), "{role:?}");
                if let Some(open) = expanded {
                    expandable[usize::from(open)] += 1;
                }
                if !node.supports_action(Action::Click) {
                    continue;
                }
                let item = match role {
                    Role::RadioButton => node.toggled().is_some(),
                    Role::Tab | Role::ListBoxOption | Role::ListItem => {
                        node.is_selected().is_some()
                    }
                    _ => false,
                };
                let toggle = node.toggled().is_some();
                let invoke = !toggle && node.is_selected().is_none() && expanded.is_none();
                assert!(
                    item || toggle || invoke || opens || closes,
                    "{role:?} {:?}",
                    node.is_selected()
                );
                clickable += 1;
            }
            control.poke(1, 0, PointerEvent::Leave);
        }
    }
    assert!(clickable > 80, "{clickable}");
    assert!(expandable[0] > 0 && expandable[1] > 0, "{expandable:?}");
}
