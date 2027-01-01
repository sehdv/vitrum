//! Where the focus of the `m13_access` example may go.

#[path = "../examples/m13_access.rs"]
#[allow(dead_code)]
mod example;

use example::*;
use vitrum::accesskit::{Action, ActionData, ActionRequest, NodeId, Toggled, TreeId};
use vitrum::{AccessAction, AccessTree, FocusId, KeyCode, Modifiers};

fn ask(app: &mut App, id: FocusId, action: Action, data: Option<ActionData>) {
    app.apply(&AccessAction {
        control: Some(id),
        request: ActionRequest {
            action,
            target_tree: TreeId::ROOT,
            target_node: NodeId(u64::from(id) + 1),
            data,
        },
    });
}

/// An app with the sound as asked, and the focus on `from`.
fn app(sound: bool, from: Option<FocusId>) -> App {
    let mut app = App::new();
    if !sound {
        ask(&mut app, SOUND, Action::Click, None);
    }
    if let Some(from) = from {
        ask(&mut app, from, Action::Focus, None);
    }
    assert_eq!(app.focused(), from);
    app
}

fn read(app: &App) -> String {
    format!("{:?}", app.tree().update(None).nodes)
}

fn stops(sound: bool) -> Vec<FocusId> {
    let mut want = vec![RESET, SOUND, SHOW, SIZE, SECTION, SEARCH];
    if sound {
        want.insert(2, VOLUME);
    }
    want
}

#[test]
fn a_disabled_slider_refuses_the_focus() {
    let froms = stops(false).into_iter().map(Some).chain([None]);
    for from in froms {
        let mut app = app(false, from);
        let before = read(&app);
        ask(&mut app, VOLUME, Action::Focus, None);
        assert_eq!(app.focused(), from);
        assert_eq!(read(&app), before, "from {from:?}");
    }
}

#[test]
fn focus_goes_exactly_where_tab_goes() {
    for sound in [true, false] {
        for shift in [false, true] {
            let modifiers = Modifiers {
                shift,
                ..Modifiers::NONE
            };
            let mut app = app(sound, None);
            let mut want = stops(sound);
            if shift {
                want.reverse();
            }
            for &id in want.iter().chain(&want) {
                app.key(modifiers, KeyCode::Tab);
                assert_eq!(app.focused(), Some(id), "sound {sound}, shift {shift}");
            }
        }
        let froms = stops(sound).into_iter().map(Some).chain([None]);
        for from in froms {
            for id in (0..=20).chain([u32::MAX]) {
                let mut app = app(sound, from);
                ask(&mut app, id, Action::Focus, None);
                let want = if stops(sound).contains(&id) {
                    Some(id)
                } else {
                    from
                };
                assert_eq!(app.focused(), want, "sound {sound}, from {from:?} to {id}");
            }
        }
    }
}

#[test]
fn the_slider_takes_the_focus_again_with_the_sound() {
    let mut app = app(true, None);
    for round in 0..2 {
        ask(&mut app, VOLUME, Action::Focus, None);
        assert_eq!(app.focused(), Some(VOLUME), "round {round}");
        // Turning the sound off moves the focus to the switch.
        ask(&mut app, SOUND, Action::Click, None);
        assert_eq!(app.focused(), Some(SOUND), "round {round}");
        ask(&mut app, VOLUME, Action::Focus, None);
        assert_eq!(app.focused(), Some(SOUND), "round {round}");
        ask(&mut app, SOUND, Action::Click, None);
    }
}

/// The sound as a screen reader reads it.
fn sound_is_on(app: &App) -> bool {
    let nodes = app.tree().update(None).nodes;
    nodes.iter().any(|(id, node)| {
        AccessTree::focus_id(*id) == Some(SOUND) && node.toggled() == Some(Toggled::True)
    })
}

#[derive(Debug, Clone, Copy)]
enum Step {
    Ask(FocusId, Action),
    Press(KeyCode, Modifiers),
    Nobody,
}

/// Every order of four of these keeps the focus where `Tab` can go.
#[test]
fn no_way_leads_to_a_disabled_slider() {
    let none = Modifiers::NONE;
    let shift = Modifiers {
        shift: true,
        ..none
    };
    let ctrl = Modifiers { ctrl: true, ..none };
    let steps = [
        Step::Ask(SOUND, Action::Click),
        Step::Ask(VOLUME, Action::Focus),
        Step::Ask(SOUND, Action::Focus),
        Step::Ask(SEARCH, Action::Focus),
        Step::Ask(PROGRESS, Action::Focus),
        Step::Ask(SEARCH, Action::Click),
        Step::Ask(SEARCH, Action::Collapse),
        Step::Ask(RESET, Action::Click),
        Step::Press(KeyCode::Tab, none),
        Step::Press(KeyCode::Tab, shift),
        Step::Press(KeyCode::Tab, ctrl),
        Step::Press(KeyCode::Space, none),
        Step::Press(KeyCode::Enter, none),
        Step::Press(KeyCode::Escape, none),
        Step::Nobody,
    ];
    let count = steps.len().pow(4);
    let mut taken = 0;
    for n in 0..count {
        let order: Vec<Step> = (0..4)
            .map(|i| steps[n / steps.len().pow(i) % steps.len()])
            .collect();
        let mut app = App::new();
        let mut sound = true;
        for (done, &step) in order.iter().enumerate() {
            let case = format!("{order:?} at {done}");
            let from = app.focused();
            let stops = stops(sound);
            match step {
                Step::Ask(id, action) => {
                    ask(&mut app, id, action, None);
                    if action == Action::Focus {
                        let want = if stops.contains(&id) { Some(id) } else { from };
                        assert_eq!(app.focused(), want, "{case}");
                    }
                }
                Step::Press(key, modifiers) => {
                    app.key(modifiers, key);
                    if key == KeyCode::Tab {
                        let len = stops.len();
                        let at =
                            from.map(|id| stops.iter().position(|&s| s == id).expect("a stop"));
                        let want = if modifiers.ctrl {
                            from
                        } else if modifiers.shift {
                            Some(stops[at.map_or(len - 1, |i| (i + len - 1) % len)])
                        } else {
                            Some(stops[at.map_or(0, |i| (i + 1) % len)])
                        };
                        assert_eq!(app.focused(), want, "{case}");
                    }
                }
                Step::Nobody => app.apply(&AccessAction {
                    control: None,
                    request: ActionRequest {
                        action: Action::Focus,
                        target_tree: TreeId::ROOT,
                        target_node: NodeId(u64::from(VOLUME) + 1),
                        data: None,
                    },
                }),
            }
            if matches!(step, Step::Nobody) {
                assert_eq!(app.focused(), from, "{case}");
            }
            sound = sound_is_on(&app);
            if !sound {
                assert_ne!(app.focused(), Some(VOLUME), "{case}");
            }
            taken += 1;
        }
    }
    assert_eq!((count, taken), (50_625, 202_500));
}

#[test]
fn a_refused_focus_leaves_the_ring() {
    for tabs in 1..=6 {
        let mut app = app(false, None);
        for _ in 0..tabs {
            app.key(Modifiers::NONE, KeyCode::Tab);
        }
        let settled = |app: &mut App| {
            for _ in 0..200 {
                app.ring_after(0.1);
            }
            format!("{:?}", app.ring_after(0.1))
        };
        let ring = settled(&mut app);
        assert_ne!(ring, "None", "{tabs} tabs");
        ask(&mut app, VOLUME, Action::Focus, None);
        assert_eq!(settled(&mut app), ring, "{tabs} tabs");
    }
}

#[test]
fn a_disabled_slider_keeps_its_value() {
    let mut app = app(false, Some(SHOW));
    let before = read(&app);
    for (action, data) in [
        (Action::SetValue, Some(ActionData::NumericValue(0.9))),
        (Action::Increment, None),
        (Action::Decrement, None),
    ] {
        ask(&mut app, VOLUME, action, data);
        assert_eq!(read(&app), before, "{action:?}");
        assert_eq!(app.focused(), Some(SHOW), "{action:?}");
    }
}
