//! The keys, arguments and painted labels of the `m13_access` example.

#[path = "../examples/m13_access.rs"]
#[allow(dead_code)]
mod example;

use example::*;
use vitrum::accesskit::{Node, Toggled};
use vitrum::{AccessTree, FocusId, KeyCode, Modifiers};

const OTHERS: [KeyCode; 4] = [
    KeyCode::Char('a'),
    KeyCode::Backspace,
    KeyCode::Delete,
    KeyCode::Escape,
];

fn press(app: &mut App, key: KeyCode) -> bool {
    app.key(Modifiers::NONE, key)
}

/// An app with the focus on `id`, reached by Tab.
fn at(id: FocusId) -> App {
    let mut app = App::new();
    for _ in 0..8 {
        press(&mut app, KeyCode::Tab);
        if app.focused() == Some(id) {
            return app;
        }
    }
    panic!("{id} is not reached by Tab");
}

fn node(app: &App, id: FocusId) -> Option<Node> {
    let nodes = app.tree().update(None).nodes;
    nodes
        .into_iter()
        .find(|(n, _)| AccessTree::focus_id(*n) == Some(id))
        .map(|(_, n)| n)
}

fn value(app: &App, id: FocusId) -> f64 {
    node(app, id).unwrap().numeric_value().unwrap()
}

fn on(app: &App, id: FocusId) -> bool {
    node(app, id).unwrap().toggled() == Some(Toggled::True)
}

fn near(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-4, "{a} is not {b}");
}

/// The chosen parts of the group `first`, which has three.
fn chosen(app: &App, first: FocusId) -> Vec<FocusId> {
    (first + 1..=first + 3)
        .filter(|&id| {
            let n = node(app, id).unwrap();
            n.is_selected() == Some(true) || n.toggled() == Some(Toggled::True)
        })
        .map(|id| id - first - 1)
        .collect()
}

/// Everything a screen reader reads.
fn read(app: &App) -> String {
    format!("{:?}", app.tree().update(None).nodes)
}

#[test]
fn space_and_enter_reset_the_volume() {
    for key in [KeyCode::Space, KeyCode::Enter] {
        let mut app = at(RESET);
        assert!(press(&mut app, key));
        near(value(&app, VOLUME), 0.5);
        near(value(&app, PROGRESS), 0.5);
    }
}

#[test]
fn keys_switch_sound_and_a_disabled_volume_stays() {
    use KeyCode::{Down, End, Enter, Home, Left, Right, Space, Up};
    let mut app = at(SOUND);
    for (key, want) in [
        (Space, false),
        (Space, true),
        (Enter, false),
        (Enter, true),
        (Left, false),
        (Left, false),
        (Right, true),
        (Down, true),
        (Up, false),
        (End, true),
        (Home, false),
    ] {
        press(&mut app, key);
        assert_eq!(on(&app, SOUND), want, "{key:?}");
        assert_eq!(node(&app, VOLUME).unwrap().is_disabled(), !want);
    }
    press(&mut app, KeyCode::Tab);
    assert_eq!(app.focused(), Some(SHOW), "the slider is passed over");
    // A slider that held the focus when the sound went off.
    let mut app = at(VOLUME);
    app.apply(&click(SOUND));
    for key in [Right, End, Home] {
        press(&mut app, key);
        near(value(&app, VOLUME), 0.4);
    }
}

fn click(id: FocusId) -> vitrum::AccessAction {
    vitrum::AccessAction {
        control: Some(id),
        request: vitrum::accesskit::ActionRequest {
            action: vitrum::accesskit::Action::Click,
            target_tree: vitrum::accesskit::TreeId::ROOT,
            target_node: vitrum::accesskit::NodeId(u64::from(id) + 1),
            data: None,
        },
    }
}

#[test]
fn keys_move_the_volume_and_the_progress() {
    use KeyCode::{Down, End, Home, Left, PageDown, PageUp, Right, Up};
    let mut app = at(VOLUME);
    for (key, want) in [
        (Right, 0.41),
        (Up, 0.42),
        (Left, 0.41),
        (Down, 0.40),
        (PageUp, 0.50),
        (PageDown, 0.40),
        (End, 1.0),
        (Right, 1.0),
        (PageUp, 1.0),
        (Home, 0.0),
        (Left, 0.0),
        (PageDown, 0.0),
    ] {
        press(&mut app, key);
        near(value(&app, VOLUME), want);
        near(value(&app, PROGRESS), want);
    }
}

#[test]
fn space_hides_and_shows_the_progress() {
    let mut app = at(SHOW);
    press(&mut app, KeyCode::Enter);
    assert!(on(&app, SHOW), "a checkbox takes only Space");
    for want in [false, true] {
        press(&mut app, KeyCode::Space);
        assert_eq!(on(&app, SHOW), want);
        assert_eq!(node(&app, PROGRESS).is_some(), want);
    }
}

#[test]
fn arrows_choose_one_option_and_wrap() {
    use KeyCode::{Down, End, Home, Left, Right, Up};
    for (id, start) in [(SIZE, 1), (SECTION, 0)] {
        let mut app = at(id);
        let mut want = start;
        assert_eq!(chosen(&app, id), [want]);
        for (key, step) in [(Right, 1), (Down, 1), (Down, 1), (Left, 2), (Up, 2)] {
            press(&mut app, key);
            want = (want + step) % 3;
            assert_eq!(chosen(&app, id), [want], "{key:?}");
        }
        for (key, to) in [(End, 2), (Right, 0), (Left, 2), (Home, 0)] {
            press(&mut app, key);
            assert_eq!(chosen(&app, id), [to], "{key:?}");
        }
    }
}

#[test]
fn escape_collapses_an_open_search_before_it_closes() {
    for key in [KeyCode::Space, KeyCode::Enter] {
        let mut app = at(SEARCH);
        press(&mut app, key);
        assert_eq!(node(&app, SEARCH).unwrap().is_expanded(), Some(true));
        assert!(press(&mut app, KeyCode::Escape), "collapses");
        assert_eq!(node(&app, SEARCH).unwrap().is_expanded(), Some(false));
        assert!(!press(&mut app, KeyCode::Escape), "closes");
        // Open, but not focused.
        press(&mut app, key);
        press(&mut app, KeyCode::Tab);
        assert!(!press(&mut app, KeyCode::Escape));
    }
}

#[test]
fn other_keys_and_no_focus_change_nothing() {
    let all = [
        KeyCode::Space,
        KeyCode::Enter,
        KeyCode::Up,
        KeyCode::Down,
        KeyCode::Left,
        KeyCode::Right,
        KeyCode::Home,
        KeyCode::End,
        KeyCode::PageUp,
        KeyCode::PageDown,
    ];
    let mut app = App::new();
    let before = read(&app);
    for key in all {
        assert!(press(&mut app, key));
    }
    assert_eq!(read(&app), before);
    for id in [RESET, SOUND, VOLUME, SHOW, SIZE, SECTION, SEARCH] {
        let mut app = at(id);
        for key in &OTHERS[..3] {
            assert!(press(&mut app, *key));
        }
        assert_eq!(read(&app), before, "{id}");
        assert!(!press(&mut app, OTHERS[3]), "Escape closes from {id}");
    }
}

#[test]
fn virtual_keys_map_to_key_codes() {
    use KeyCode::*;
    let table = [
        (0x09, Tab),
        (0x0D, Enter),
        (0x1B, Escape),
        (0x20, Space),
        (0x21, PageUp),
        (0x22, PageDown),
        (0x23, End),
        (0x24, Home),
        (0x25, Left),
        (0x26, Up),
        (0x27, Right),
        (0x28, Down),
    ];
    for code in 0..256 {
        let want = table.iter().find(|(v, _)| *v == code).map(|(_, k)| *k);
        assert_eq!(key_code(code), want, "{code:#x}");
    }
}

#[test]
fn a_held_space_or_enter_acts_once() {
    use KeyCode::*;
    for key in [Space, Enter, Tab, Escape, Up, Down, Left, Right, Home, End] {
        let once = matches!(key, Space | Enter);
        // Bit 30 of `lParam`: the key was already down.
        for (lparam, repeat) in [(0, false), (0x0039_0001, false), (0x4039_0001, true)] {
            assert_eq!(acts(key, lparam), !(once && repeat), "{key:?} {lparam:#x}");
        }
    }
}

#[test]
fn only_a_whole_seconds_argument_is_accepted() {
    let parse = |line: &str| seconds(line.split_whitespace().map(String::from)).ok();
    assert_eq!(parse(""), Some(None));
    let two = std::time::Duration::from_secs(2);
    assert_eq!(parse("--seconds 2"), Some(Some(two)));
    for line in [
        "--seconds 2 extra",
        "--seconds 2 --seconds 2",
        "--seconds",
        "--seconds x",
        "--seconds -1",
        "--seconds 1.5",
        "--minutes 2",
        "2",
        "extra --seconds 2",
    ] {
        assert_eq!(parse(line), None, "{line}");
    }
}

fn texts(app: &App) -> Vec<String> {
    app.labels().into_iter().map(|l| l.text).collect()
}

fn has(app: &App, text: &str) -> bool {
    texts(app).iter().any(|t| t == text)
}

#[test]
fn labels_tell_every_state_apart() {
    let app = App::new();
    for text in [
        "Reset",
        "Sound: on",
        "Volume 40%",
        "[x] Show progress",
        "Progress 40%",
        "Size",
        "( ) Small",
        "(o) Medium",
        "( ) Large",
        "Section",
        "> Home <",
        "Files",
        "About",
        "Search: closed",
    ] {
        assert!(has(&app, text), "{text} is not in {:?}", texts(&app));
    }
    assert!(app.labels().iter().all(|l| !l.dim));

    let mut app = at(SOUND);
    press(&mut app, KeyCode::Space);
    assert!(has(&app, "Sound: off"));
    let dim: Vec<String> = app
        .labels()
        .into_iter()
        .filter(|l| l.dim)
        .map(|l| l.text)
        .collect();
    assert_eq!(dim, ["Volume 40% (disabled)"]);

    let mut app = at(SHOW);
    press(&mut app, KeyCode::Space);
    assert!(has(&app, "[ ] Show progress"));
    assert!(!texts(&app).iter().any(|t| t.starts_with("Progress")));

    let mut app = at(SECTION);
    press(&mut app, KeyCode::Right);
    assert!(has(&app, "Home") && has(&app, "> Files <"));

    let mut app = at(SEARCH);
    press(&mut app, KeyCode::Enter);
    assert!(has(&app, "Search: open"));
}

#[test]
fn labels_start_outside_every_control() {
    for app in [App::new(), at(SEARCH)] {
        let mut app = app;
        if app.focused() == Some(SEARCH) {
            press(&mut app, KeyCode::Enter);
        }
        let search = if app.focused() == Some(SEARCH) {
            SEARCH_OPEN_AT
        } else {
            SEARCH_AT
        };
        let lenses = [
            RESET_AT,
            SOUND_AT,
            VOLUME_AT,
            SHOW_AT,
            PROGRESS_AT,
            SIZE_AT,
            SECTION_AT,
            search,
        ];
        for l in app.labels() {
            // A line of the default font is about 16 pixels high.
            let (x, top, bottom) = (l.x as f32, l.y as f32, (l.y + 16) as f32);
            let under = lenses
                .iter()
                .any(|r| x >= r.x && x < r.x + r.width && bottom > r.y && top < r.y + r.height);
            assert!(!under, "{} is under a control", l.text);
            assert!(
                (0..440).contains(&l.x) && (0..=404).contains(&l.y),
                "{}",
                l.text
            );
        }
    }
}
