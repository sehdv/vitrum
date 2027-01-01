//! Nodes of the compound controls, against the ARIA Authoring Practices.
//!
//! Sources of the roles: "Combobox" (editable, list popup), "Menu and Menubar"
//! (menu, menubar), "Grid" (table), "Toolbar" toggle buttons (toggle group).
//! A one-time code is a group of password fields, a text area and a pill input
//! are text boxes, a spinner is a "progressbar" without a value and a scroll
//! area has no pattern. What reaches Windows follows accesskit_windows: a row
//! is a list item, the only row-like role that shows its selection.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

use accesskit_consumer::{NodeRef, Tree, common_filter};
use vitrum::accesskit::{Action, HasPopup, Node, Role, SortDirection, Toggled};
use vitrum::components::code_input::GlassCodeInput;
use vitrum::components::combobox::GlassCombobox;
use vitrum::components::menu::{GlassMenu, MenuItem};
use vitrum::components::menubar::GlassMenuBar;
use vitrum::components::pill_input::GlassPillInput;
use vitrum::components::scroll_area::GlassScrollArea;
use vitrum::components::spinner::GlassSpinner;
use vitrum::components::table::GlassTable;
use vitrum::components::text_area::GlassTextArea;
use vitrum::components::toggle_group::GlassToggleGroup;
use vitrum::components::{PointerEvent, UiRect};
use vitrum::{AccessTree, Accessible, KeyCode, Modifiers};

thread_local! {
    /// Bytes this thread has asked for.
    static ASKED: Cell<usize> = const { Cell::new(0) };
}

struct Counting;

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let _ = ASKED.try_with(|n| n.set(n.get() + layout.size()));
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static COUNTING: Counting = Counting;

const ACTIONS: [Action; 7] = [
    Action::Click,
    Action::Focus,
    Action::Increment,
    Action::Decrement,
    Action::SetValue,
    Action::Expand,
    Action::Collapse,
];

fn area() -> UiRect {
    UiRect::new(0.0, 0.0, 400.0, 200.0)
}

fn words(all: &[&str]) -> Vec<String> {
    all.iter().map(|&s| s.to_owned()).collect()
}

fn node(control: &dyn Accessible) -> Node {
    control.access_node("N")
}

/// Every part up to the first wrong index among the first \`upto\`.
fn parts(control: &dyn Accessible, upto: usize) -> Vec<Option<Node>> {
    (0..upto).map(|i| control.access_item(i, "P")).collect()
}

#[track_caller]
fn check(node: &Node, role: Role, actions: &[Action]) {
    assert_eq!(node.role(), role);
    assert_eq!(node.numeric_value(), None, "{role:?}");
    for action in ACTIONS {
        assert_eq!(
            node.supports_action(action),
            actions.contains(&action),
            "{role:?} {action:?}"
        );
    }
}

/// What holds for every node: Windows can use what it offers, a hidden node
/// offers nothing and a consumer accepts the tree.
#[track_caller]
fn sound(control: &dyn Accessible, upto: usize) {
    let mut tree = AccessTree::new("compound");
    let all = std::iter::once(node(control)).chain(parts(control, upto).into_iter().flatten());
    for (id, node) in (1..).zip(all) {
        let role = node.role();
        let expanded = node.is_expanded();
        assert_eq!(
            node.supports_action(Action::Expand),
            expanded == Some(false),
            "{role:?}"
        );
        assert_eq!(
            node.supports_action(Action::Collapse),
            expanded == Some(true),
            "{role:?}"
        );
        if node.supports_action(Action::SetValue) {
            assert!(node.value().is_some(), "{role:?}");
        }
        if node.supports_action(Action::Click) {
            let item = matches!(role, Role::ListBoxOption | Role::ListItem)
                && node.is_selected().is_some();
            let text = matches!(
                role,
                Role::TextInput | Role::MultilineTextInput | Role::PasswordInput
            );
            let invoke = !text && node.is_selected().is_none() && node.has_popup().is_none();
            assert!(
                item || node.toggled().is_some() || expanded.is_some() || invoke,
                "{role:?}"
            );
        }
        if node.is_hidden() {
            assert!(
                ACTIONS.iter().all(|&a| !node.supports_action(a)),
                "{role:?}"
            );
        }
        tree.set(id, area(), node);
    }
    let _ = Tree::new(tree.update(None), false);
    for index in [usize::MAX, usize::MAX - 1] {
        assert!(control.access_item(index, "P").is_none(), "{index}");
    }
}

#[test]
fn a_code_is_in_no_node() {
    let mut code = GlassCodeInput::new(area(), 6, true);
    for step in 0..4 {
        match step {
            1 => {
                code.on_key(KeyCode::Char('q'));
            }
            2 => {
                code.paste("QZXJWK");
            }
            3 => code.reject(),
            _ => {}
        }
        let group = node(&code);
        check(&group, Role::Group, &[Action::Focus]);
        assert_eq!(group.size_of_set(), Some(6));
        let boxes = parts(&code, 7);
        assert!(boxes[6].is_none());
        for (i, part) in boxes.iter().take(6).enumerate() {
            let part = part.as_ref().expect("a box");
            check(part, Role::PasswordInput, &[]);
            assert_eq!(
                (part.position_in_set(), part.size_of_set()),
                (Some(i), Some(6))
            );
        }
        for node in boxes.into_iter().flatten().chain([group]) {
            assert_eq!(node.value(), None);
            let text = format!("{node:?}");
            assert!(!text.contains("QZXJWK") && !text.contains('Q'), "{text}");
        }
        sound(&code, 8);
    }
    for (digits, boxes) in [(0, 1), (1, 1), (12, 12), (usize::MAX, 12)] {
        let code = GlassCodeInput::new(area(), digits, false);
        assert_eq!(node(&code).size_of_set(), Some(boxes));
        assert!(code.access_item(boxes, "P").is_none());
        sound(&code, boxes);
    }
}

/// The node of a combobox and its options agree with its getters.
#[track_caller]
fn combobox_follows(c: &GlassCombobox) {
    let field = node(c);
    let turn = if c.is_open() {
        Action::Collapse
    } else {
        Action::Expand
    };
    check(
        &field,
        Role::EditableComboBox,
        &[Action::Click, Action::Focus, Action::SetValue, turn],
    );
    assert_eq!(field.value(), Some(c.edit().text()));
    assert_eq!(field.is_expanded(), Some(c.is_open()));
    let size = c.matches().len();
    assert_eq!(field.size_of_set(), Some(size));
    assert!(c.access_item(size, "P").is_none());
    for i in 0..size {
        let option = c.access_item(i, "P").expect("an option");
        let actions: &[Action] = if c.is_open() { &[Action::Click] } else { &[] };
        check(&option, Role::ListBoxOption, actions);
        assert_eq!(option.is_hidden(), !c.is_open());
        assert_eq!(option.is_selected(), Some(c.highlighted() == Some(i)));
        assert_eq!(
            (option.position_in_set(), option.size_of_set()),
            (Some(i), Some(size))
        );
    }
    sound(c, size + 1);
}

#[test]
fn a_combobox_lists_its_matches() {
    let mut c = GlassCombobox::new(area(), words(&["Apple", "Banana", "Grape"]), 20.0, 2);
    combobox_follows(&c);
    c.type_char('a');
    assert_eq!(node(&c).value(), Some("a"));
    combobox_follows(&c);
    c.on_key(Modifiers::NONE, KeyCode::Down);
    c.on_key(Modifiers::NONE, KeyCode::Down);
    combobox_follows(&c);
    c.on_key(Modifiers::NONE, KeyCode::Enter);
    combobox_follows(&c);
    c.set_options(Vec::new());
    combobox_follows(&c);
}

fn action(label: &str, enabled: bool) -> MenuItem {
    MenuItem::Action {
        id: 1,
        label: label.to_owned(),
        enabled,
    }
}

fn items() -> Vec<MenuItem> {
    let check = |on| MenuItem::Check {
        id: 2,
        label: "Check".to_owned(),
        on,
        enabled: true,
    };
    let sub = |enabled| MenuItem::Submenu {
        label: "Sub".to_owned(),
        items: vec![action("Inner", true), check(false)],
        enabled,
    };
    vec![
        action("Open", true),
        MenuItem::Separator,
        check(true),
        action("Grey", false),
        sub(true),
        sub(false),
    ]
}

/// The parts are the items of the deepest open panel; a separator is none.
#[track_caller]
fn menu_follows(menu: &GlassMenu) {
    let whole = node(menu);
    let actions: &[Action] = if menu.is_open() {
        &[Action::Focus]
    } else {
        &[]
    };
    check(&whole, Role::Menu, actions);
    assert_eq!(whole.is_hidden(), !menu.is_open());
    let panels = menu.panels();
    let shown = panels.last().map_or(&[][..], |p| p.items);
    let size = shown.iter().filter(|i| **i != MenuItem::Separator).count();
    assert_eq!(whole.size_of_set(), Some(size));
    let mut position = 0;
    for (i, item) in shown.iter().enumerate() {
        let part = menu.access_item(i, "P");
        let (role, enabled, toggled, popup) = match item {
            MenuItem::Action { enabled, .. } => (Role::MenuItem, *enabled, None, false),
            MenuItem::Check { enabled, on, .. } => (
                Role::MenuItemCheckBox,
                *enabled,
                Some(Toggled::from(*on)),
                false,
            ),
            MenuItem::Submenu { enabled, .. } => (Role::MenuItem, *enabled, None, true),
            MenuItem::Separator => {
                assert!(part.is_none(), "{i}");
                continue;
            }
        };
        let part = part.expect("an item");
        let actions: &[Action] = match (enabled, popup) {
            (false, _) => &[],
            (true, false) => &[Action::Click],
            (true, true) => &[Action::Click, Action::Expand],
        };
        check(&part, role, actions);
        assert_eq!(part.is_disabled(), !enabled, "{i}");
        assert_eq!(part.toggled(), toggled, "{i}");
        assert_eq!(part.is_selected(), None);
        assert_eq!(part.has_popup(), popup.then_some(HasPopup::Menu));
        assert_eq!(part.is_expanded(), (popup && enabled).then_some(false));
        assert_eq!(
            (part.position_in_set(), part.size_of_set()),
            (Some(position), Some(size))
        );
        position += 1;
    }
    assert!(menu.access_item(shown.len(), "P").is_none());
    sound(menu, shown.len() + 1);
}

#[test]
fn a_menu_gives_the_items_of_its_deepest_panel() {
    let mut menu = GlassMenu::new(items(), 20.0, 100.0);
    menu_follows(&menu);
    assert!(menu.access_item(0, "P").is_none());
    menu.open_at([0.0, 0.0], area());
    menu_follows(&menu);
    menu.on_key(KeyCode::End);
    menu.on_key(KeyCode::Right);
    assert_eq!(menu.panels().len(), 2);
    assert_eq!(node(&menu).size_of_set(), Some(2));
    menu_follows(&menu);
    menu.close();
    menu_follows(&menu);
    menu_follows(&GlassMenu::new(Vec::new(), f32::NAN, f32::INFINITY));
}

/// The parts are the titles.
#[track_caller]
fn bar_follows(bar: &GlassMenuBar) {
    let whole = node(bar);
    check(&whole, Role::MenuBar, &[Action::Focus]);
    assert_eq!(whole.size_of_set(), Some(bar.count()));
    for i in 0..bar.count() {
        let title = bar.access_item(i, "P").expect("a title");
        let open = bar.open_index() == Some(i);
        let turn = if open {
            Action::Collapse
        } else {
            Action::Expand
        };
        check(&title, Role::MenuItem, &[Action::Click, turn]);
        assert_eq!(title.is_expanded(), Some(open));
        assert_eq!(title.has_popup(), Some(HasPopup::Menu));
        assert_eq!(
            (title.position_in_set(), title.size_of_set()),
            (Some(i), Some(bar.count()))
        );
    }
    assert!(bar.access_item(bar.count(), "P").is_none());
    if let Some(menu) = bar.open_menu() {
        menu_follows(menu);
    }
    sound(bar, bar.count() + 1);
}

fn bar(titles: usize, width: f32) -> GlassMenuBar {
    let menus = (0..titles)
        .map(|i| (format!("M{i}"), width, items()))
        .collect();
    GlassMenuBar::new(area(), menus, 20.0, 100.0)
}

#[test]
fn a_menubar_gives_its_titles() {
    let mut b = bar(3, 60.0);
    bar_follows(&b);
    b.activate();
    for key in [
        KeyCode::Right,
        KeyCode::Down,
        KeyCode::End,
        KeyCode::Right,
        KeyCode::Escape,
    ] {
        b.on_key(key, area());
        bar_follows(&b);
    }
    // Titles cut off at the edge are still there.
    bar_follows(&bar(5, 300.0));
    bar_follows(&bar(0, f32::NAN));
}

#[track_caller]
fn table_follows(t: &GlassTable) {
    let (columns, rows) = (t.columns(), t.rows());
    let whole = node(t);
    check(&whole, Role::Grid, &[Action::Focus]);
    assert!(whole.is_multiselectable());
    for c in 0..columns {
        let header = t.access_item(c, "P").expect("a header");
        check(&header, Role::ColumnHeader, &[Action::Click]);
        let sort = t.sort().filter(|s| s.0 == c).map(|(_, up)| {
            if up {
                SortDirection::Ascending
            } else {
                SortDirection::Descending
            }
        });
        assert_eq!(header.sort_direction(), sort, "{c}");
        assert_eq!(header.is_selected(), None);
        assert_eq!(
            (header.position_in_set(), header.size_of_set()),
            (Some(c), Some(columns))
        );
    }
    for r in (0..rows.min(20)).chain(rows.checked_sub(1)) {
        // With columns before them, the last of usize::MAX rows has no index.
        let Some(row) = columns.checked_add(r).and_then(|i| t.access_item(i, "P")) else {
            assert!(r >= i32::MAX as usize, "{r}");
            continue;
        };
        check(&row, Role::ListItem, &[Action::Click]);
        assert_eq!(row.is_selected(), Some(t.selected().contains(&r)), "{r}");
        assert_eq!(row.sort_direction(), None);
        assert_eq!(
            (row.position_in_set(), row.size_of_set()),
            (Some(r), Some(rows))
        );
    }
    if let Some(past) = columns.checked_add(rows) {
        assert!(t.access_item(past, "P").is_none());
    }
    sound(t, columns + rows.min(20));
}

fn table(columns: usize, rows: usize) -> GlassTable {
    GlassTable::new(area(), vec![100.0; columns], rows, 20.0, 24.0)
}

#[test]
fn a_table_gives_headers_then_rows() {
    let mut t = table(3, 5);
    table_follows(&t);
    // A press on the second header sorts by it, the next one reverses.
    for _ in 0..3 {
        t.on_pointer(Modifiers::NONE, PointerEvent::Down { x: 150.0, y: 10.0 });
        t.on_pointer(Modifiers::NONE, PointerEvent::Up { x: 150.0, y: 10.0 });
        table_follows(&t);
    }
    for key in [KeyCode::Down, KeyCode::Down, KeyCode::Space, KeyCode::End] {
        t.on_key(Modifiers::NONE, key);
        table_follows(&t);
    }
    for (columns, rows) in [(0, 0), (0, 3), (3, 0), (2, usize::MAX)] {
        table_follows(&table(columns, rows));
    }
    // The last row whose position Windows can count.
    let (long, last) = (table(2, usize::MAX), i32::MAX as usize - 1);
    assert!(long.access_item(2 + last, "P").is_some());
    assert!(long.access_item(3 + last, "P").is_none());
}

#[track_caller]
fn toggles_follow(g: &GlassToggleGroup) {
    let whole = node(g);
    check(&whole, Role::Group, &[Action::Focus]);
    assert_eq!(whole.size_of_set(), Some(g.count()));
    for i in 0..g.count() {
        let button = g.access_item(i, "P").expect("a button");
        check(&button, Role::Button, &[Action::Click]);
        assert_eq!(button.toggled(), Some(Toggled::from(g.is_on(i))), "{i}");
        assert_eq!(button.is_selected(), None);
        assert_eq!(
            (button.position_in_set(), button.size_of_set()),
            (Some(i), Some(g.count()))
        );
    }
    assert!(g.access_item(g.count(), "P").is_none());
    sound(g, g.count() + 1);
}

#[test]
fn a_toggle_group_gives_toggle_buttons() {
    let mut g = GlassToggleGroup::new(area(), 3);
    toggles_follow(&g);
    for key in [KeyCode::Space, KeyCode::End, KeyCode::Enter, KeyCode::Space] {
        g.on_key(key);
        toggles_follow(&g);
    }
    toggles_follow(&GlassToggleGroup::new(area(), 0));
    toggles_follow(&GlassToggleGroup::new(area(), usize::MAX));
}

#[test]
fn text_fields_give_their_text() {
    let mut text = GlassTextArea::new(area(), 100);
    let mut pill = GlassPillInput::new(area(), 100);
    pill.set_focused(true);
    for (typed, in_area, in_pill) in [("", "", ""), ("ab\ncd", "ab\ncd", "ab cd")] {
        text.edit_mut().insert(typed);
        pill.insert(typed);
        assert_eq!(pill.text(), in_pill);
        for (control, role, value) in [
            (&text as &dyn Accessible, Role::MultilineTextInput, in_area),
            (&pill, Role::TextInput, in_pill),
        ] {
            let field = node(control);
            check(&field, role, &[Action::Focus, Action::SetValue]);
            assert_eq!(field.value(), Some(value));
            assert!(control.access_item(0, "P").is_none());
            sound(control, 2);
        }
    }
}

#[test]
fn a_spinner_and_a_scroll_area_have_no_value() {
    let mut spinner = GlassSpinner::new(area());
    for active in [false, true, false] {
        spinner.set_active(active);
        let it = node(&spinner);
        check(&it, Role::ProgressIndicator, &[]);
        assert_eq!(it.is_hidden(), !active);
        sound(&spinner, 1);
    }
    for content in [[0.0, 0.0], [4000.0, 4000.0], [f32::NAN, f32::INFINITY]] {
        let scroll = GlassScrollArea::new(area(), content);
        check(&node(&scroll), Role::ScrollView, &[Action::Focus]);
        assert!(scroll.access_item(0, "P").is_none());
        sound(&scroll, 1);
    }
}

#[test]
fn the_nodes_follow_any_keys() {
    let keys = [
        KeyCode::Up,
        KeyCode::Down,
        KeyCode::Left,
        KeyCode::Right,
        KeyCode::Home,
        KeyCode::End,
        KeyCode::PageDown,
        KeyCode::Enter,
        KeyCode::Space,
        KeyCode::Escape,
        KeyCode::Backspace,
        KeyCode::Char('a'),
        KeyCode::Char('s'),
    ];
    let mut combo = GlassCombobox::new(area(), words(&["a", "as", "sa", "x"]), 20.0, 2);
    let mut menu = GlassMenu::new(items(), 20.0, 100.0);
    let mut b = bar(3, 60.0);
    let mut t = table(2, 6);
    let mut g = GlassToggleGroup::new(area(), 4);
    let mut seed = 0x2545_f491_4f6c_dd1d_u64;
    for _ in 0..600 {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        let key = keys[(seed % keys.len() as u64) as usize];
        let mods = Modifiers {
            ctrl: seed & (1 << 40) != 0,
            shift: seed & (1 << 41) != 0,
            ..Modifiers::NONE
        };
        combo.on_key(mods, key);
        if let KeyCode::Char(c) = key {
            combo.type_char(c);
        }
        if !menu.is_open() {
            menu.open_at([0.0, 0.0], area());
        }
        menu.on_key(key);
        if b.highlighted().is_none() {
            b.activate();
        }
        b.on_key(key, area());
        t.on_key(mods, key);
        g.on_key(key);
        combobox_follows(&combo);
        menu_follows(&menu);
        bar_follows(&b);
        table_follows(&t);
        toggles_follow(&g);
    }
}

#[test]
fn one_node_does_not_copy_a_long_list() {
    let many = (0..100_000).map(|i| i.to_string()).collect();
    let mut combo = GlassCombobox::new(area(), many, 20.0, 5);
    combo.on_key(Modifiers::NONE, KeyCode::Down);
    let mut t = table(3, usize::MAX);
    t.on_key(Modifiers::NONE, KeyCode::Down);
    let long: &[&dyn Accessible] = &[&combo, &t];
    for control in long {
        let before = ASKED.get();
        let nodes = (node(*control), control.access_item(50_000, "P"));
        let asked = ASKED.get() - before;
        assert!(nodes.1.is_some() && asked < 4096, "{asked}");
    }
}

#[test]
fn no_control_is_left_without_a_description() {
    // Shown only: no keys, and nothing for a pointer to do.
    let not_controls = [
        ("GlassBadge", "a count drawn on another control"),
        ("GlassCard", "a plate behind content; hover only lifts it"),
        ("GlassChatBubble", "a plate behind a message"),
        ("GlassEmptyState", "a placeholder plate"),
        ("GlassKeycap", "a picture of a key"),
        ("GlassMetricTile", "a plate behind a number"),
        ("GlassScene", "a list of lenses to draw"),
        ("GlassShimmer", "a loading effect"),
        ("GlassStatPill", "a plate behind a number"),
        ("GlassStatusPill", "a plate behind a state"),
        ("GlassVisualTokens", "style values"),
        ("GlassWaveform", "a drawing of sound"),
    ];
    let read = |dir: &str, prefix: &str| -> String {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(dir);
        std::fs::read_dir(dir)
            .expect("a source directory")
            .map(|entry| entry.expect("an entry").path())
            .filter(|path| {
                path.is_file()
                    && path
                        .file_name()
                        .is_some_and(|n| n.to_string_lossy().starts_with(prefix))
            })
            .map(|path| std::fs::read_to_string(path).expect("a source file"))
            .collect()
    };
    let name =
        |rest: &str| -> String { rest.chars().take_while(|c| c.is_alphanumeric()).collect() };
    let (components, access) = (read("src/components", ""), read("src", "access"));
    let declared: Vec<String> = components
        .split("pub struct Glass")
        .skip(1)
        .map(|rest| format!("Glass{}", name(rest)))
        .collect();
    assert!(declared.len() > 60, "{}", declared.len());
    let described: Vec<String> = access.split("Accessible for ").skip(1).map(name).collect();
    for control in &declared {
        let listed = not_controls.iter().any(|(other, _)| other == control);
        assert!(
            described.contains(control) != listed,
            "{control}: needs an Accessible impl or a reason here, not both"
        );
    }
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/components");
    let files: Vec<String> = std::fs::read_dir(dir)
        .expect("the components")
        .map(|e| std::fs::read_to_string(e.expect("an entry").path()).expect("a source file"))
        .collect();
    for (other, _) in not_controls {
        let declaring = format!("pub struct {other}");
        let file = files.iter().find(|f| {
            f.split(&declaring)
                .skip(1)
                .any(|r| r.starts_with([' ', '<', ';', '(']))
        });
        let file = file.unwrap_or_else(|| panic!("{other} is gone"));
        // A pointer method that returns nothing tells the app nothing.
        let hover = "pub fn on_pointer(&mut self, event: PointerEvent) {";
        let pointer = file.matches("fn on_pointer").count();
        let quiet = pointer == 0 || (other == "GlassCard" && file.contains(hover));
        assert!(!file.contains("fn on_key") && quiet, "{other} takes input");
    }
}

/// What Windows can reach, asked of the consumer that the adapter is built on.
#[track_caller]
fn reachable(control: &dyn Accessible, upto: usize) {
    let mut tree = AccessTree::new("compound");
    let all = std::iter::once(node(control)).chain(parts(control, upto).into_iter().flatten());
    let mut count = 0;
    for (id, node) in (1..).zip(all) {
        tree.set(id, area(), node);
        count += 1;
    }
    let consumer = Tree::new(tree.update(None), false);
    let nodes: Vec<NodeRef> = consumer.state().root().children().collect();
    assert_eq!(nodes.len(), count);
    for n in nodes {
        let role = n.role();
        if n.is_clickable(&common_filter) {
            let item =
                matches!(role, Role::ListBoxOption | Role::ListItem) && n.is_selected().is_some();
            assert!(
                item || n.is_invocable(&common_filter)
                    || n.supports_toggle()
                    || n.supports_expand_collapse(),
                "{role:?}"
            );
        }
        if n.supports_action(Action::SetValue, &common_filter) {
            assert!(
                n.has_value() && !n.label_comes_from_value() && !n.is_read_only(),
                "{role:?}"
            );
        }
    }
}

#[test]
fn hostile_controls_stay_sound_and_reachable() {
    let odd = [0.0, -7.0, 1e30, f32::MAX, f32::INFINITY, f32::NAN];
    let texts = [
        "",
        " ",
        "é\u{301}👩\u{200d}💻",
        "a\r\nb\tc",
        &"x".repeat(5000),
    ];
    let mut cases = 0;
    for (i, &v) in odd.iter().enumerate() {
        let bounds = UiRect {
            x: v,
            y: v,
            width: v,
            height: v,
        };
        let text = texts[i % texts.len()];
        let mut combo = GlassCombobox::new(bounds, words(&[text, text, ""]), v, usize::MAX);
        let mut menu = GlassMenu::new(items(), v, v);
        menu.open_at([v, v], bounds);
        let mut bar = GlassMenuBar::new(bounds, vec![(text.to_owned(), v, Vec::new())], v, v);
        bar.activate();
        bar.on_key(KeyCode::Down, bounds);
        let mut t = GlassTable::new(bounds, vec![v; 3], 4, v, v);
        t.on_pointer(Modifiers::NONE, PointerEvent::Down { x: v, y: v });
        let mut area_ = GlassTextArea::new(bounds, usize::MAX);
        area_.edit_mut().insert(text);
        let mut pill = GlassPillInput::new(bounds, 0);
        pill.set_focused(true);
        pill.insert(text);
        let code = GlassCodeInput::new(bounds, i, true);
        let toggles = GlassToggleGroup::new(bounds, i);
        let mut spinner = GlassSpinner::new(bounds);
        spinner.set_active(true);
        spinner.step(v);
        let scroll = GlassScrollArea::new(bounds, [v, v]);
        for _ in 0..2 {
            let all: [&dyn Accessible; 10] = [
                &combo, &menu, &bar, &t, &area_, &pill, &code, &toggles, &spinner, &scroll,
            ];
            for control in all {
                sound(control, 20);
                reachable(control, 20);
                cases += 1;
            }
            combo.on_key(Modifiers::NONE, KeyCode::Down);
        }
    }
    assert_eq!(cases, 120);
}

/// A menu that goes deeper than the menu allows, with an empty submenu.
fn deep(level: usize) -> Vec<MenuItem> {
    let sub = |label: &str, items| MenuItem::Submenu {
        label: label.to_owned(),
        items,
        enabled: true,
    };
    let mut all = vec![MenuItem::Separator, sub("Empty", Vec::new())];
    if level < 6 {
        all.push(sub("Deeper", deep(level + 1)));
    }
    all.push(action("Leaf", true));
    all
}

#[test]
fn every_offered_submenu_opens() {
    let mut menu = GlassMenu::new(deep(0), 20.0, 100.0);
    menu.open_at([0.0, 0.0], area());
    let mut opened = 0;
    loop {
        let depth = menu.panels().len();
        menu_follows(&menu);
        reachable(&menu, 8);
        let offers = |i: usize| {
            menu.access_item(i, "P")
                .is_some_and(|n| n.supports_action(Action::Expand))
        };
        let offered: Vec<usize> = (0..8).filter(|&i| offers(i)).collect();
        for &i in &offered {
            let mut copy = GlassMenu::new(deep(0), 20.0, 100.0);
            copy.open_at([0.0, 0.0], area());
            for _ in 1..depth {
                copy.on_key(KeyCode::Home);
                copy.on_key(KeyCode::Down);
                copy.on_key(KeyCode::Right);
            }
            assert_eq!(copy.panels().len(), depth);
            // Arrows skip what is disabled, so count the presses from the top.
            copy.on_key(KeyCode::Home);
            while copy.panels()[depth - 1].highlighted != Some(i) {
                copy.on_key(KeyCode::Down);
            }
            copy.on_key(KeyCode::Right);
            assert_eq!(copy.panels().len(), depth + 1, "item {i} at depth {depth}");
            menu_follows(&copy);
            opened += 1;
        }
        if offered.len() < 2 {
            break;
        }
        menu.on_key(KeyCode::Home);
        menu.on_key(KeyCode::Down);
        menu.on_key(KeyCode::Right);
    }
    // Two in each of three levels, none in the fourth.
    assert_eq!((opened, menu.panels().len()), (6, 4));
}

#[test]
fn every_offered_click_and_value_can_be_carried_out() {
    // Options, including those scrolled out of view.
    let options = words(&["a", "ab", "abc", "b", "ba", "ä", "a"]);
    let shut = GlassCombobox::new(area(), options.clone(), 20.0, 2);
    for i in 0..shut.matches().len() {
        let mut c = shut.clone();
        c.on_key(Modifiers::NONE, KeyCode::Down);
        while c.highlighted() != Some(i) {
            c.on_key(Modifiers::NONE, KeyCode::Down);
        }
        let wanted = c.matches()[i];
        assert_eq!(c.on_key(Modifiers::NONE, KeyCode::Enter), Some(wanted));
        combobox_follows(&c);
    }
    // Headers, including those outside the table.
    for rows in [0, 5] {
        for column in 0..10 {
            let mut t = table(10, rows);
            let at = t.column_bounds(column);
            t.on_wheel([at.x, 0.0]);
            for _ in 0..600 {
                t.step(1.0 / 60.0);
            }
            let at = t.column_bounds(column);
            let (x, y) = (at.x + 0.5 * at.width, 10.0);
            t.on_pointer(Modifiers::NONE, PointerEvent::Down { x, y });
            assert_eq!(t.sort(), Some((column, true)), "{rows} rows");
            table_follows(&t);
        }
    }
    // Titles, including those cut off at the edge.
    for title in 0..5 {
        let mut b = bar(5, 300.0);
        b.activate();
        for _ in 0..title {
            b.on_key(KeyCode::Right, area());
        }
        b.on_key(KeyCode::Down, area());
        assert_eq!(b.open_index(), Some(title));
        bar_follows(&b);
    }
    // A new value, from any old one.
    let long = "é".repeat(100_000);
    let values = ["", "one", "Ünï 👩\u{200d}💻", long.as_str(), ""];
    let mut c = GlassCombobox::new(area(), options, 20.0, 2);
    let mut text = GlassTextArea::new(area(), usize::MAX);
    let mut pill = GlassPillInput::new(area(), usize::MAX);
    pill.set_focused(true);
    for value in values {
        let end = c.edit().text().len();
        c.set_caret(0, false);
        c.set_caret(end, true);
        if !c.insert(value) {
            c.cut();
        }
        text.edit_mut().set_text(value);
        pill.set_caret(0, false);
        pill.set_caret(pill.text().len(), true);
        if !pill.insert(value) {
            pill.cut();
        }
        let all: [&dyn Accessible; 3] = [&c, &text, &pill];
        for control in all {
            assert_eq!(node(control).value(), Some(value));
            reachable(control, 10);
        }
    }
}

#[test]
fn a_filled_code_looks_like_an_empty_one() {
    let mut cases = 0;
    for digits in 1..=12 {
        let empty = GlassCodeInput::new(area(), digits, true);
        let seen = |c: &GlassCodeInput| (node(c), parts(c, digits + 1));
        let mut code = empty.clone();
        for c in "K7QZ9WX2J4VB8".chars() {
            code.on_key(KeyCode::Char(c));
            assert_eq!(seen(&code), seen(&empty), "{digits} boxes after {c}");
            cases += 1;
        }
        assert_eq!(code.code().len(), digits);
        for key in [
            KeyCode::Home,
            KeyCode::Delete,
            KeyCode::End,
            KeyCode::Backspace,
        ] {
            code.on_key(key);
            assert_eq!(seen(&code), seen(&empty), "{digits} boxes, {key:?}");
        }
        code.paste("ZZ-9 9");
        code.reject();
        code.step(0.1);
        assert_eq!(seen(&code), seen(&empty), "{digits} boxes, shaking");
    }
    assert_eq!(cases, 12 * 13);
}

#[test]
fn a_long_menu_is_not_copied() {
    let mut long = vec![action("A", true); 100_000];
    long[1] = MenuItem::Separator;
    let mut menu = GlassMenu::new(long, 20.0, 100.0);
    menu.open_at([0.0, 0.0], area());
    let many = bar(1000, 10.0);
    for (control, index) in [(&menu as &dyn Accessible, 99_999), (&many, 999)] {
        let before = ASKED.get();
        let nodes = (node(control), control.access_item(index, "P"));
        let asked = ASKED.get() - before;
        assert!(nodes.1.is_some() && asked < 4096, "{asked}");
    }
    let last = menu.access_item(99_999, "P").expect("the last item");
    assert_eq!(
        (last.position_in_set(), last.size_of_set()),
        (Some(99_998), Some(99_999))
    );
}
