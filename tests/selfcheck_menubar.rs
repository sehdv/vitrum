//! Behaviour of `GlassMenuBar`: layout, pointer, keys, end state and lenses.

use vitrum::KeyCode::{self, Char, Down, End, Enter, Escape, Home, Left, Right, Space, Tab, Up};
use vitrum::components::{GlassMenuBar, MenuEvent, MenuItem, PointerEvent, UiRect};

const H: f32 = 30.0;
const W: f32 = 100.0;
const NOTHING: MenuEvent = MenuEvent::Nothing;
const CLOSED: MenuEvent = MenuEvent::Closed;

fn act(id: u32, enabled: bool) -> MenuItem {
    MenuItem::Action {
        id,
        label: format!("i{id}"),
        enabled,
    }
}

fn sub(items: Vec<MenuItem>) -> MenuItem {
    MenuItem::Submenu {
        label: "more".into(),
        items,
        enabled: true,
    }
}

/// Titles at x 0, 60 and 120, each 60 wide. File: disabled, 1, submenu [2, 3],
/// 4. Edit: check 10, 11. view: 20.
fn menus() -> Vec<(String, f32, Vec<MenuItem>)> {
    let file = vec![
        act(0, false),
        act(1, true),
        sub(vec![act(2, true), act(3, true)]),
        act(4, true),
    ];
    let check = MenuItem::Check {
        id: 10,
        label: "Wrap".into(),
        on: false,
        enabled: true,
    };
    vec![
        ("File".into(), 60.0, file),
        ("Edit".into(), 60.0, vec![check, act(11, true)]),
        ("view".into(), 60.0, vec![act(20, true)]),
    ]
}

fn screen() -> UiRect {
    UiRect::new(0.0, 0.0, 800.0, 600.0)
}

fn bar_of(menus: Vec<(String, f32, Vec<MenuItem>)>, bounds: UiRect) -> GlassMenuBar {
    GlassMenuBar::new(bounds, menus, H, W)
}

fn bar() -> GlassMenuBar {
    bar_of(menus(), UiRect::new(0.0, 0.0, 400.0, 30.0))
}

fn key(b: &mut GlassMenuBar, k: KeyCode) -> MenuEvent {
    b.on_key(k, screen())
}

fn ptr(b: &mut GlassMenuBar, e: PointerEvent) -> MenuEvent {
    b.on_pointer(e, screen())
}

fn down(b: &mut GlassMenuBar, x: f32, y: f32) -> MenuEvent {
    ptr(b, PointerEvent::Down { x, y })
}

fn mv(b: &mut GlassMenuBar, x: f32, y: f32) -> MenuEvent {
    ptr(b, PointerEvent::Move { x, y })
}

fn up(b: &mut GlassMenuBar, x: f32, y: f32) -> MenuEvent {
    ptr(b, PointerEvent::Up { x, y })
}

/// Highlighted title, open title, highlighted item of every open level.
type State = (Option<usize>, Option<usize>, Vec<Option<usize>>);

fn state(b: &GlassMenuBar) -> State {
    let items = b.panels().iter().map(|p| p.highlighted).collect();
    (b.highlighted(), b.open_index(), items)
}

fn closed_on(title: usize) -> State {
    (Some(title), None, vec![])
}

fn open_on(title: usize, items: &[Option<usize>]) -> State {
    (Some(title), Some(title), items.to_vec())
}

fn out() -> State {
    (None, None, vec![])
}

/// Title widths, and the place and width each title gets.
type Cut<'a> = (&'a [f32], &'a [(f32, f32)]);

#[test]
fn titles_are_cut_at_the_edge_and_never_leave_the_bar() {
    let bounds = UiRect::new(10.0, 5.0, 100.0, 30.0);
    let cases: [Cut; 4] = [
        (
            &[60.0, 60.0, 60.0],
            &[(10.0, 60.0), (70.0, 40.0), (110.0, 0.0)],
        ),
        (
            &[0.0, -5.0, 30.0],
            &[(10.0, 0.0), (10.0, 0.0), (10.0, 30.0)],
        ),
        (
            &[f32::NAN, f32::INFINITY, 30.0],
            &[(10.0, 0.0), (10.0, 0.0), (10.0, 30.0)],
        ),
        (
            &[f32::MAX, f32::MAX, 30.0],
            &[(10.0, 100.0), (110.0, 0.0), (110.0, 0.0)],
        ),
    ];
    for (widths, expected) in cases {
        let list = widths
            .iter()
            .map(|&w| ("t".to_string(), w, vec![]))
            .collect();
        let b = bar_of(list, bounds);
        for (i, &(x, width)) in expected.iter().enumerate() {
            assert_eq!(
                b.title_bounds(i),
                UiRect::new(x, 5.0, width, 30.0),
                "{widths:?} {i}"
            );
        }
        for i in [3, usize::MAX] {
            assert_eq!(b.title_bounds(i).width, 0.0);
            assert!(b.title_bounds(i).x <= 110.0);
        }
    }
}

#[test]
fn an_empty_bar_does_nothing() {
    let mut b = bar_of(vec![], UiRect::new(0.0, 0.0, 400.0, 30.0));
    b.activate();
    for k in [Left, Right, Down, Enter, Home, End, Char('a'), Escape] {
        assert_eq!(key(&mut b, k), NOTHING);
    }
    assert_eq!(down(&mut b, 10.0, 10.0), NOTHING);
    assert_eq!(state(&b), out());
    assert_eq!(b.title_bounds(0).width, 0.0);
    assert_eq!(b.lenses().len(), 1);
}

#[test]
fn a_press_opens_below_and_a_second_press_or_a_press_outside_closes() {
    let mut b = bar();
    assert_eq!(down(&mut b, 70.0, 10.0), NOTHING);
    assert_eq!(state(&b), open_on(1, &[None]));
    assert_eq!(b.panels()[0].bounds, UiRect::new(60.0, 30.0, W, 2.0 * H));
    assert_eq!(down(&mut b, 70.0, 10.0), CLOSED);
    assert_eq!(state(&b), out());

    // Outside, and on the bar beside the last title.
    for (x, y) in [(500.0, 300.0), (300.0, 10.0)] {
        down(&mut b, 10.0, 10.0);
        assert_eq!(down(&mut b, x, y), CLOSED);
        assert_eq!(state(&b), out());
        assert_eq!(down(&mut b, x, y), NOTHING);
    }

    // A press on another title switches; one inside the panel does not close.
    down(&mut b, 10.0, 10.0);
    assert_eq!(down(&mut b, 130.0, 10.0), NOTHING);
    assert_eq!(state(&b), open_on(2, &[None]));
    assert_eq!(down(&mut b, 130.0, 45.0), NOTHING);
    assert_eq!(b.open_index(), Some(2));
}

#[test]
fn moving_switches_menus_only_while_one_is_open() {
    let mut b = bar();
    mv(&mut b, 70.0, 10.0);
    assert_eq!(state(&b), out());
    b.activate();
    mv(&mut b, 70.0, 10.0);
    assert_eq!(state(&b), closed_on(0));
    b.activate();

    down(&mut b, 10.0, 10.0);
    for (x, title) in [(70.0, 1), (130.0, 2), (10.0, 0)] {
        assert_eq!(mv(&mut b, x, 10.0), NOTHING);
        assert_eq!(state(&b), open_on(title, &[None]));
    }
    for (x, y) in [(300.0, 10.0), (500.0, 300.0)] {
        mv(&mut b, x, y);
        assert_eq!(b.open_index(), Some(0));
    }
    ptr(&mut b, PointerEvent::Leave);
    assert_eq!(state(&b), open_on(0, &[None]));
}

#[test]
fn a_click_on_a_title_never_activates_but_dragging_to_an_item_does() {
    // A screen too low for the panel moves it up over the bar.
    for low in [screen(), UiRect::new(0.0, 0.0, 800.0, 40.0)] {
        for jitter in [false, true] {
            let mut b = bar();
            b.on_pointer(PointerEvent::Down { x: 70.0, y: 10.0 }, low);
            if jitter {
                b.on_pointer(PointerEvent::Move { x: 71.0, y: 11.0 }, low);
            }
            let released = b.on_pointer(PointerEvent::Up { x: 71.0, y: 11.0 }, low);
            assert_eq!(released, NOTHING, "{low:?} {jitter}");
            assert_eq!(b.open_index(), Some(1));
        }
    }

    let mut b = bar();
    down(&mut b, 10.0, 10.0);
    mv(&mut b, 10.0, 75.0);
    assert_eq!(up(&mut b, 10.0, 75.0), MenuEvent::Activated(1));
    assert_eq!(state(&b), out());

    // Drag across titles, then release on an item of the other menu.
    down(&mut b, 10.0, 10.0);
    mv(&mut b, 70.0, 10.0);
    mv(&mut b, 70.0, 75.0);
    assert_eq!(up(&mut b, 70.0, 75.0), MenuEvent::Activated(11));
    assert_eq!(state(&b), out());
}

#[test]
fn a_disabled_item_stays_put() {
    let mut b = bar();
    down(&mut b, 10.0, 10.0);
    mv(&mut b, 10.0, 45.0);
    assert_eq!(down(&mut b, 10.0, 45.0), NOTHING);
    assert_eq!(up(&mut b, 10.0, 45.0), NOTHING);
    assert_eq!(state(&b), open_on(0, &[None]));
}

#[test]
fn keys_without_an_open_menu() {
    // Start title, key, event, state.
    let cases = [
        (0, Right, NOTHING, closed_on(1)),
        (2, Right, NOTHING, closed_on(0)),
        (0, Left, NOTHING, closed_on(2)),
        (1, Home, NOTHING, closed_on(0)),
        (0, End, NOTHING, closed_on(2)),
        (0, Down, NOTHING, open_on(0, &[Some(1)])),
        (0, Enter, NOTHING, open_on(0, &[Some(1)])),
        (0, Space, NOTHING, open_on(0, &[Some(1)])),
        (0, Up, NOTHING, open_on(0, &[Some(3)])),
        (0, Char('e'), NOTHING, closed_on(1)),
        (0, Char('V'), NOTHING, closed_on(2)),
        (2, Char('f'), NOTHING, closed_on(0)),
        (1, Char('e'), NOTHING, closed_on(1)),
        (1, Char('z'), NOTHING, closed_on(1)),
        (1, Tab, NOTHING, closed_on(1)),
        (1, Escape, CLOSED, out()),
    ];
    for (start, k, event, expected) in cases {
        let mut b = bar();
        b.activate();
        for _ in 0..start {
            key(&mut b, Right);
        }
        assert_eq!(key(&mut b, k), event, "{start} {k:?}");
        assert_eq!(state(&b), expected, "{start} {k:?}");
    }
    let mut b = bar();
    for k in [
        Left,
        Right,
        Down,
        Up,
        Enter,
        Space,
        Home,
        End,
        Char('e'),
        Escape,
    ] {
        assert_eq!(key(&mut b, k), NOTHING);
        assert_eq!(state(&b), out(), "{k:?}");
    }
}

#[test]
fn keys_with_an_open_menu() {
    // Keys after opening File on item 1, then the last event and state.
    let sub_open = [Down, Right];
    let cases: [(&[KeyCode], MenuEvent, State); 13] = [
        (&[Left], NOTHING, open_on(2, &[Some(0)])),
        (&[Right], NOTHING, open_on(1, &[Some(0)])),
        (&[Down], NOTHING, open_on(0, &[Some(2)])),
        (&[Home], NOTHING, open_on(0, &[Some(1)])),
        (&[End], NOTHING, open_on(0, &[Some(3)])),
        (&[Char('m')], NOTHING, open_on(0, &[Some(2)])),
        (&sub_open, NOTHING, open_on(0, &[Some(2), Some(0)])),
        (&[Down, Right, Right], NOTHING, open_on(1, &[Some(0)])),
        (&[Down, Right, Left], NOTHING, open_on(0, &[Some(2)])),
        (&[Down, Right, Escape], NOTHING, open_on(0, &[Some(2)])),
        (&[Escape], CLOSED, closed_on(0)),
        (&[Escape, Escape], CLOSED, out()),
        (&[Enter], MenuEvent::Activated(1), out()),
    ];
    for (keys, event, expected) in cases {
        let mut b = bar();
        b.activate();
        key(&mut b, Down);
        let mut last = NOTHING;
        for &k in keys {
            last = key(&mut b, k);
        }
        assert_eq!(last, event, "{keys:?}");
        assert_eq!(state(&b), expected, "{keys:?}");
    }
}

#[test]
fn right_enters_a_submenu_the_pointer_opened() {
    let mut b = bar();
    down(&mut b, 10.0, 10.0);
    mv(&mut b, 10.0, 105.0);
    b.step(0.25);
    assert_eq!(state(&b), open_on(0, &[Some(2), None]));
    key(&mut b, Right);
    assert_eq!(state(&b), open_on(0, &[Some(2), Some(0)]));
}

#[test]
fn a_check_stays_flipped_and_activate_leaves_an_open_bar() {
    let mut b = bar();
    for on in [true, false] {
        b.activate();
        key(&mut b, Right);
        key(&mut b, Down);
        assert_eq!(key(&mut b, Space), MenuEvent::Activated(10));
        assert_eq!(state(&b), out());
        down(&mut b, 70.0, 10.0);
        assert!(matches!(b.panels()[0].items[0], MenuItem::Check { on: v, .. } if v == on));
        b.activate();
        assert_eq!(state(&b), out());
    }
}

#[test]
fn non_finite_positions_are_ignored() {
    let mut b = bar();
    down(&mut b, 10.0, 10.0);
    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        for (x, y) in [(bad, 10.0), (10.0, bad)] {
            assert_eq!(down(&mut b, x, y), NOTHING);
            assert_eq!(mv(&mut b, x, y), NOTHING);
            assert_eq!(up(&mut b, x, y), NOTHING);
            assert_eq!(state(&b), open_on(0, &[None]));
        }
    }
}

#[test]
fn a_cut_off_title_is_reachable_and_has_no_highlight_lens() {
    let mut b = bar_of(menus(), UiRect::new(0.0, 0.0, 100.0, 30.0));
    b.activate();
    key(&mut b, End);
    assert_eq!(b.lenses().len(), 1);
    key(&mut b, Down);
    assert_eq!(state(&b), open_on(2, &[Some(0)]));
    assert_eq!(b.panels()[0].bounds.x, 100.0);
}

#[test]
fn empty_and_disabled_menus_open_without_a_highlight() {
    for items in [vec![], vec![act(1, false), MenuItem::Separator]] {
        let mut b = bar_of(vec![("a".into(), 60.0, items)], screen());
        b.activate();
        for k in [Down, Down, Up, Enter, Right, Left] {
            assert_eq!(key(&mut b, k), NOTHING);
            assert_eq!(state(&b), open_on(0, &[None]));
        }
    }
}

#[test]
fn lenses_follow_the_state_and_step_settles() {
    let deep = vec![sub(vec![sub(vec![sub(vec![act(1, true)])])])];
    let mut list = vec![("deep".to_string(), 60.0, deep)];
    list.extend(menus());
    let mut b = bar_of(list, UiRect::new(0.0, 0.0, 400.0, 30.0));
    assert_eq!(b.lenses().len(), 1);
    assert!(!b.step(0.016));
    b.activate();
    assert_eq!(b.lenses().len(), 2);
    for k in [Down, Right, Right, Right] {
        key(&mut b, k);
    }
    // Bar, title, four panels and the item highlight.
    assert_eq!(b.lenses().len(), 7);
    key(&mut b, Right);
    assert!(b.step(0.016), "the title highlight slides");
    for _ in 0..200 {
        b.step(0.016);
    }
    assert!(!b.step(0.016));
    assert!((b.lenses()[1].x - b.title_bounds(1).x).abs() < 0.5);
}

/// Small repeatable generator for the random walk.
fn pick(seed: &mut u64, n: usize) -> usize {
    *seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
    (*seed >> 33) as usize % n
}

#[test]
fn random_input_keeps_the_state_consistent() {
    let keys = [
        Left,
        Right,
        Up,
        Down,
        Home,
        End,
        Enter,
        Space,
        Escape,
        Tab,
        Char('e'),
        Char('é'),
        Char('m'),
        Char('?'),
    ];
    let xs = [
        -1.0,
        0.0,
        10.0,
        59.9,
        60.0,
        70.0,
        119.9,
        130.0,
        179.0,
        200.0,
        500.0,
        f32::NAN,
    ];
    let ys = [
        -1.0,
        0.0,
        10.0,
        29.9,
        30.0,
        45.0,
        75.0,
        105.0,
        135.0,
        200.0,
        f32::INFINITY,
    ];
    let mut odd = menus();
    odd.push((
        "Éditer".into(),
        40.0,
        vec![sub(vec![]), sub(vec![act(30, false)])],
    ));
    odd.push((String::new(), 0.0, vec![]));
    let sets = [
        menus(),
        odd,
        vec![("e".into(), 60.0, vec![act(1, true)])],
        vec![],
    ];
    let areas = [
        screen(),
        UiRect::new(0.0, 0.0, 800.0, 40.0),
        UiRect::new(0.0, 0.0, 150.0, 200.0),
        UiRect::new(0.0, 0.0, 0.0, 0.0),
    ];
    let mut cases = 0;
    let (mut activated, mut deep) = (0, 0);
    for (s, set) in sets.iter().enumerate() {
        for width in [0.0, 100.0, 400.0] {
            for within in areas {
                for run in 0..40_u64 {
                    let mut seed = run + 1;
                    let mut b = bar_of(set.clone(), UiRect::new(0.0, 0.0, width, 30.0));
                    let mut trace = Vec::new();
                    for _ in 0..150 {
                        let (x, y) = (xs[pick(&mut seed, 12)], ys[pick(&mut seed, 11)]);
                        let step = pick(&mut seed, 16);
                        let k = keys[pick(&mut seed, keys.len())];
                        trace.push((step, k, x, y));
                        let at = |what: &str| format!("{what}: {s} {width} {within:?} {trace:?}");
                        let event = match step {
                            0..=5 => b.on_key(k, within),
                            6 | 7 => b.on_pointer(PointerEvent::Down { x, y }, within),
                            8..=10 => b.on_pointer(PointerEvent::Move { x, y }, within),
                            11 | 12 => b.on_pointer(PointerEvent::Up { x, y }, within),
                            13 => b.on_pointer(PointerEvent::Leave, within),
                            14 => {
                                b.step(0.25);
                                NOTHING
                            }
                            _ => {
                                if pick(&mut seed, 3) == 0 {
                                    b.activate();
                                }
                                NOTHING
                            }
                        };
                        match event {
                            MenuEvent::Activated(_) => {
                                activated += 1;
                                assert_eq!(state(&b), out(), "{}", at("activated"));
                            }
                            MenuEvent::Closed => {
                                assert_eq!(b.open_index(), None, "{}", at("closed"))
                            }
                            MenuEvent::Nothing => {}
                        }
                        let panels = b.panels().len();
                        deep += usize::from(panels > 1);
                        assert_eq!(b.open_index().is_some(), panels > 0, "{}", at("panels"));
                        if let Some(open) = b.open_index() {
                            assert_eq!(b.highlighted(), Some(open), "{}", at("open"));
                        }
                        assert!(
                            b.highlighted().is_none_or(|i| i < set.len()),
                            "{}",
                            at("range")
                        );
                        let lenses = b.lenses().len();
                        assert!(
                            (1 + panels..=3 + panels).contains(&lenses),
                            "{}",
                            at("lenses")
                        );
                    }
                    for _ in 0..400 {
                        b.step(0.016);
                    }
                    assert!(!b.step(0.016), "{s} {width} {within:?} {run} never settles");
                    cases += 1;
                }
            }
        }
    }
    assert_eq!(cases, 4 * 3 * 4 * 40);
    assert!(activated > 100 && deep > 100, "{activated} {deep}");
}

#[test]
fn a_move_to_where_the_pointer_already_is_does_not_undo_the_keys() {
    let mut b = bar();
    down(&mut b, 10.0, 10.0);
    mv(&mut b, 11.0, 10.0);
    up(&mut b, 11.0, 10.0);
    key(&mut b, Right);
    mv(&mut b, 11.0, 10.0);
    assert_eq!(state(&b), open_on(1, &[Some(0)]));
    mv(&mut b, 12.0, 10.0);
    assert_eq!(state(&b), open_on(0, &[None]), "a real move switches back");
}

#[test]
fn a_lost_release_does_not_swallow_the_next_click_on_an_item() {
    let low = UiRect::new(0.0, 0.0, 800.0, 40.0);
    let mut b = bar();
    b.on_pointer(PointerEvent::Down { x: 70.0, y: 15.0 }, low);
    // The release never arrives. The panel now covers the title.
    let top = b.panels()[0].bounds.y;
    assert!(top <= 0.0);
    let y = b.panels()[0].item_rect(0).unwrap().y + 1.0;
    assert!(y < 30.0, "the item lies over the title");
    b.on_pointer(PointerEvent::Down { x: 70.0, y }, low);
    let released = b.on_pointer(PointerEvent::Up { x: 70.0, y }, low);
    assert_eq!(released, MenuEvent::Activated(10));
}

#[test]
fn neighbours_wrap_at_every_depth_and_title() {
    // One menu is its own neighbour.
    let mut b = bar_of(vec![("a".into(), 60.0, vec![act(1, true)])], screen());
    b.activate();
    key(&mut b, Down);
    for k in [Left, Right] {
        key(&mut b, k);
        assert_eq!(state(&b), open_on(0, &[Some(0)]));
    }
    // A leaf on the fourth level, and the disabled fifth.
    let deep = vec![sub(vec![sub(vec![sub(vec![
        sub(vec![act(1, true)]),
        act(2, true),
    ])])])];
    let mut b = bar_of(
        vec![("d".into(), 60.0, deep), ("é".into(), 60.0, vec![])],
        screen(),
    );
    b.activate();
    for k in [Down, Right, Right, Right] {
        key(&mut b, k);
    }
    assert_eq!(b.panels().len(), 4);
    key(&mut b, Right);
    assert_eq!(state(&b), open_on(1, &[None]));
    b.activate();
    b.activate();
    key(&mut b, Char('É'));
    assert_eq!(state(&b), closed_on(1));
}
