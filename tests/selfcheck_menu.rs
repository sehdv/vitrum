//! Behaviour of `GlassMenu`: keys, pointer, submenu timing, placement and lenses.

use vitrum::KeyCode;
use vitrum::components::{GlassMenu, MenuEvent, MenuItem, PointerEvent, UiRect};

const H: f32 = 30.0;
const W: f32 = 100.0;
const SCREEN: (f32, f32) = (800.0, 600.0);

fn act(id: u32, label: &str) -> MenuItem {
    MenuItem::Action {
        id,
        label: label.into(),
        enabled: true,
    }
}

fn off(id: u32, label: &str) -> MenuItem {
    MenuItem::Action {
        id,
        label: label.into(),
        enabled: false,
    }
}

fn sub(label: &str, items: Vec<MenuItem>) -> MenuItem {
    MenuItem::Submenu {
        label: label.into(),
        items,
        enabled: true,
    }
}

/// Rows: 0 New (y 0), 1 separator (30), 2 disabled (40), 3 Share (70),
/// 4 Wrap check (100), 5 Quit (130).
fn items() -> Vec<MenuItem> {
    vec![
        act(1, "New"),
        MenuItem::Separator,
        off(2, "Nope"),
        sub(
            "Share",
            vec![off(20, "x"), act(21, "Mail"), act(22, "Link")],
        ),
        MenuItem::Check {
            id: 3,
            label: "Wrap".into(),
            on: false,
            enabled: true,
        },
        act(4, "quit"),
    ]
}

fn screen() -> UiRect {
    UiRect::new(0.0, 0.0, SCREEN.0, SCREEN.1)
}

fn opened_at(x: f32, y: f32) -> GlassMenu {
    let mut m = GlassMenu::new(items(), H, W);
    m.open_at([x, y], screen());
    m
}

fn opened() -> GlassMenu {
    opened_at(0.0, 0.0)
}

fn marks(m: &GlassMenu) -> Vec<Option<usize>> {
    m.panels().iter().map(|p| p.highlighted).collect()
}

fn mv(m: &mut GlassMenu, x: f32, y: f32) -> MenuEvent {
    m.on_pointer(PointerEvent::Move { x, y })
}

fn up(m: &mut GlassMenu, x: f32, y: f32) -> MenuEvent {
    m.on_pointer(PointerEvent::Up { x, y })
}

fn down(m: &mut GlassMenu, x: f32, y: f32) -> MenuEvent {
    m.on_pointer(PointerEvent::Down { x, y })
}

fn keys(m: &mut GlassMenu, keys: &[KeyCode]) -> MenuEvent {
    keys.iter().fold(MenuEvent::Nothing, |_, &k| m.on_key(k))
}

#[test]
fn keys_move_wrap_open_and_close() {
    use KeyCode::{Char, Down, End, Enter, Home, Left, Right, Space, Tab, Up};
    let cases: &[(&[KeyCode], &[Option<usize>])] = &[
        (&[], &[None]),
        (&[Down], &[Some(0)]),
        (&[Up], &[Some(5)]),
        (&[Down, Down], &[Some(3)]),
        (&[Down, Down, Up], &[Some(0)]),
        (&[Up, Down], &[Some(0)]),
        (&[Down, Up], &[Some(5)]),
        (&[End], &[Some(5)]),
        (&[End, Home], &[Some(0)]),
        (&[Down, Down, Right], &[Some(3), Some(1)]),
        (&[Down, Down, Enter], &[Some(3), Some(1)]),
        (&[Down, Down, Space], &[Some(3), Some(1)]),
        (&[Down, Down, Right, Left], &[Some(3)]),
        (&[Down, Down, Right, KeyCode::Escape], &[Some(3)]),
        (&[Down, Down, Right, Down, Down], &[Some(3), Some(1)]),
        (&[Down, Right], &[Some(0)]),
        (&[Down, Left, Tab], &[Some(0)]),
        (&[Char('w')], &[Some(4)]),
        (&[Char('Q')], &[Some(5)]),
        (&[Char('s')], &[Some(3)]),
        (&[Char('w'), Char('n')], &[Some(0)]),
        (&[Char('w'), Char('w')], &[Some(4)]),
        (&[Char('z')], &[None]),
        (&[Down, Char('z')], &[Some(0)]),
    ];
    for (seq, want) in cases {
        let mut m = opened();
        assert_eq!(keys(&mut m, seq), MenuEvent::Nothing, "{seq:?}");
        assert_eq!(marks(&m), *want, "{seq:?}");
    }
    let mut m = opened();
    assert_eq!(m.on_key(KeyCode::Escape), MenuEvent::Closed);
    assert!(!m.is_open() && m.panels().is_empty());
    assert_eq!(m.on_key(Down), MenuEvent::Nothing);
    assert_eq!(mv(&mut m, 5.0, 5.0), MenuEvent::Nothing);
}

#[test]
fn activation_reports_the_id_and_closes_all_levels() {
    use KeyCode::{Down, End, Enter, Right, Space};
    for key in [Enter, Space] {
        let mut m = opened();
        keys(&mut m, &[Down, Down, Right]);
        assert_eq!(m.on_key(key), MenuEvent::Activated(21));
        assert!(!m.is_open());
    }
    // (row centre, expected event)
    for (y, want) in [
        (15.0, MenuEvent::Activated(1)),
        (35.0, MenuEvent::Nothing),
        (55.0, MenuEvent::Nothing),
        (115.0, MenuEvent::Activated(3)),
        (145.0, MenuEvent::Activated(4)),
        (900.0, MenuEvent::Nothing),
    ] {
        let mut m = opened();
        mv(&mut m, 50.0, y);
        assert_eq!(up(&mut m, 50.0, y), want, "{y}");
        assert_eq!(m.is_open(), want == MenuEvent::Nothing, "{y}");
    }
    let mut m = opened();
    for want in [true, false] {
        m.open_at([0.0, 0.0], screen());
        keys(&mut m, &[End, KeyCode::Up]);
        assert_eq!(m.on_key(Enter), MenuEvent::Activated(3));
        m.open_at([0.0, 0.0], screen());
        assert!(matches!(m.panels()[0].items[4], MenuItem::Check { on, .. } if on == want));
    }
    assert_eq!(keys(&mut m, &[Enter]), MenuEvent::Nothing);
}

#[test]
fn up_needs_a_move_or_down_since_open_at() {
    let mut m = opened();
    assert_eq!(up(&mut m, 50.0, 15.0), MenuEvent::Nothing);
    assert!(m.is_open());
    down(&mut m, 50.0, 15.0);
    assert_eq!(up(&mut m, 50.0, 15.0), MenuEvent::Activated(1));
    m.open_at([0.0, 0.0], screen());
    assert_eq!(up(&mut m, 50.0, 15.0), MenuEvent::Nothing);
    mv(&mut m, 50.0, 145.0);
    assert_eq!(up(&mut m, 50.0, 145.0), MenuEvent::Activated(4));
}

#[test]
fn a_submenu_opens_after_resting() {
    let mut m = opened();
    mv(&mut m, 50.0, 85.0);
    assert_eq!(marks(&m), [Some(3)]);
    assert!(m.step(0.1));
    assert!(m.step(0.09));
    mv(&mut m, 60.0, 90.0); // same item: the rest goes on
    assert_eq!(m.panels().len(), 1);
    m.step(0.011);
    assert_eq!(marks(&m), [Some(3), None]);
    // Back to another row, from the parent side of the submenu.
    mv(&mut m, 40.0, 145.0);
    assert_eq!(marks(&m), [Some(5)]);

    let mut m = opened();
    mv(&mut m, 50.0, 85.0);
    m.step(0.15);
    mv(&mut m, 50.0, 15.0);
    mv(&mut m, 50.0, 85.0);
    m.step(0.15);
    assert_eq!(m.panels().len(), 1);
    // Releasing on the row opens it at once.
    up(&mut m, 50.0, 85.0);
    assert_eq!(m.panels().len(), 2);
    mv(&mut m, 150.0, 115.0);
    assert_eq!(marks(&m), [Some(3), Some(1)]);
    assert_eq!(up(&mut m, 150.0, 115.0), MenuEvent::Activated(21));
}

#[test]
fn keys_continue_in_a_hovered_submenu() {
    for key in [KeyCode::Right, KeyCode::Enter, KeyCode::Down] {
        let mut m = opened();
        mv(&mut m, 50.0, 85.0);
        m.step(0.2);
        m.on_key(key);
        assert_eq!(marks(&m), [Some(3), Some(1)], "{key:?}");
    }
}

/// Opens `Share` by pointer with the root at `x` and leaves the pointer at
/// `from` (relative to the root) on the `Share` row.
fn aiming(x: f32, from: [f32; 2]) -> GlassMenu {
    let mut m = opened_at(x, 0.0);
    mv(&mut m, x + from[0], from[1]);
    m.step(0.2);
    assert_eq!(m.panels().len(), 2);
    m
}

#[test]
fn a_diagonal_path_keeps_the_submenu_for_a_while() {
    // The second root opens its submenu to the left.
    for (x, from, to) in [
        (0.0, [50.0, 85.0], [70.0, 105.0]),
        (700.0, [50.0, 85.0], [30.0, 105.0]),
    ] {
        let mut m = aiming(x, from);
        mv(&mut m, x + to[0], to[1]);
        assert_eq!(marks(&m), [Some(3), None], "held {x}");
        assert!(m.step(0.29));
        mv(&mut m, x + to[0] + (to[0] - from[0]) * 0.1, to[1] + 2.0);
        assert_eq!(marks(&m), [Some(3), None], "still held {x}");
        m.step(0.02);
        assert_eq!(marks(&m), [Some(4)], "gave up {x}");
    }
    // Straight down, or away from the submenu: not held.
    for (x, from, to) in [
        (0.0, [50.0, 85.0], [50.0, 105.0]),
        (0.0, [50.0, 85.0], [30.0, 105.0]),
        (700.0, [50.0, 85.0], [70.0, 105.0]),
    ] {
        let mut m = aiming(x, from);
        mv(&mut m, x + to[0], to[1]);
        assert_eq!(marks(&m), [Some(4)], "{x} {to:?}");
    }
    // Arriving in the submenu ends the wait.
    let mut m = aiming(0.0, [50.0, 85.0]);
    mv(&mut m, 70.0, 105.0);
    mv(&mut m, 150.0, 115.0);
    m.step(1.0);
    assert_eq!(marks(&m), [Some(3), Some(1)]);
    // A repeated event is no movement.
    let mut m = aiming(0.0, [50.0, 85.0]);
    mv(&mut m, 50.0, 85.0);
    assert!(!m.step(1.0));
}

#[test]
fn outside_presses_close_and_noise_changes_nothing() {
    let mut m = opened();
    assert_eq!(down(&mut m, 50.0, 15.0), MenuEvent::Nothing);
    mv(&mut m, 50.0, 85.0);
    m.step(0.1);
    for dt in [f32::NAN, f32::INFINITY, -1.0, 0.0] {
        m.step(dt);
    }
    for v in [f32::NAN, f32::INFINITY] {
        assert_eq!(down(&mut m, v, 15.0), MenuEvent::Nothing);
        mv(&mut m, 50.0, v);
        up(&mut m, v, v);
    }
    assert_eq!(marks(&m), [Some(3)]);
    m.step(0.1);
    assert_eq!(m.panels().len(), 2);
    assert_eq!(down(&mut m, 150.0, 115.0), MenuEvent::Nothing);
    m.on_pointer(PointerEvent::Leave);
    assert_eq!(marks(&m), [Some(3), None]);
    assert!(m.is_open());
    assert_eq!(down(&mut m, 500.0, 500.0), MenuEvent::Closed);
    assert!(!m.is_open());
}

#[test]
fn panels_stay_inside() {
    let within = UiRect::new(10.0, 20.0, 400.0, 300.0);
    // (opened at, expected root origin); the root is 100 x 160.
    for (at, want) in [
        ([10.0, 20.0], [10.0, 20.0]),
        ([400.0, 20.0], [300.0, 20.0]),
        ([10.0, 300.0], [10.0, 160.0]),
        ([410.0, 320.0], [310.0, 160.0]),
        ([-50.0, -50.0], [10.0, 20.0]),
        ([900.0, 900.0], [310.0, 160.0]),
    ] {
        let mut m = GlassMenu::new(items(), H, W);
        m.open_at(at, within);
        let b = m.panels()[0].bounds;
        assert_eq!(
            [b.x, b.y, b.width, b.height],
            [want[0], want[1], W, 160.0],
            "{at:?}"
        );
        m.on_key(KeyCode::Down);
        keys(&mut m, &[KeyCode::Down, KeyCode::Right]);
        let c = m.panels()[1].bounds;
        let right = b.x + W;
        let x = if right + W <= 410.0 { right } else { b.x - W };
        assert_eq!([c.x, c.y], [x, (b.y + 70.0).min(320.0 - 90.0)], "{at:?}");
    }
    let small = UiRect::new(10.0, 20.0, 60.0, 50.0);
    let mut m = GlassMenu::new(items(), H, W);
    m.open_at([40.0, 40.0], small);
    let b = m.panels()[0].bounds;
    assert_eq!([b.x, b.y], [10.0, 20.0]);
    let p = &m.panels()[0];
    let rows: Vec<_> = (0..3).map(|i| p.item_rect(i).unwrap()).collect();
    assert_eq!(
        [rows[0].height, rows[1].height, rows[2].y],
        [30.0, 10.0, 60.0]
    );
    assert_eq!(p.item_rect(6), None);
}

#[test]
fn at_most_four_levels() {
    let mut tree = vec![act(9, "leaf")];
    for _ in 0..6 {
        tree = vec![sub("s", tree)];
    }
    let mut m = GlassMenu::new(tree, H, W);
    m.open_at([0.0, 0.0], screen());
    m.on_key(KeyCode::Down);
    for _ in 0..10 {
        m.on_key(KeyCode::Right);
        m.on_key(KeyCode::Enter);
    }
    let panels = m.panels();
    assert_eq!(panels.len(), 4);
    assert_eq!(panels[3].highlighted, None);
    assert!(matches!(
        panels[3].items[0],
        MenuItem::Submenu { enabled: false, .. }
    ));
}

#[test]
fn nothing_to_choose_does_not_hang() {
    use KeyCode::{Char, Down, End, Enter, Home, Left, Right, Space, Up};
    for items in [
        vec![],
        vec![MenuItem::Separator, off(1, "a"), MenuItem::Separator],
    ] {
        let mut m = GlassMenu::new(items, f32::NAN, -1.0);
        m.open_at([f32::NAN, 0.0], screen());
        for key in [Up, Down, Home, End, Right, Left, Enter, Space, Char('a')] {
            assert_eq!(m.on_key(key), MenuEvent::Nothing);
        }
        assert!(m.is_open());
        assert_eq!(marks(&m), [None]);
        assert_eq!(m.lenses().len(), 1);
        m.close();
        assert!(!m.is_open());
    }
}

#[test]
fn one_lens_per_panel_and_one_for_the_highlight() {
    let mut m = GlassMenu::new(items(), H, W);
    assert!(m.lenses().is_empty());
    m.open_at([0.0, 0.0], screen());
    assert_eq!(m.lenses().len(), 1);
    m.on_key(KeyCode::Down);
    assert_eq!(m.lenses().len(), 2);
    assert_eq!(m.lenses()[1].y, 0.0);
    m.on_key(KeyCode::Down);
    assert!(m.step(0.016), "the highlight slides");
    for _ in 0..100 {
        m.step(0.016);
    }
    assert_eq!(m.lenses()[1].y, 70.0);
    mv(&mut m, 50.0, 85.0);
    m.step(0.2);
    // The submenu has no highlight yet: the lens stays on the parent row.
    assert_eq!(m.lenses().len(), 3);
    assert_eq!(m.lenses()[2].y, 70.0);
    m.on_key(KeyCode::Down);
    for _ in 0..100 {
        m.step(0.016);
    }
    let l = m.lenses()[2];
    assert_eq!([l.x, l.y], [100.0, 100.0]);
    m.close();
    assert!(m.lenses().is_empty());
    assert!(!m.step(0.016));
}

/// Disabled ids are 1000 and up, so an activation of one is visible.
fn tree() -> Vec<MenuItem> {
    let deep = |n: u32| {
        (0..4).fold(vec![act(n, "leaf"), off(1000 + n, "no")], |inner, level| {
            vec![
                off(1100 + n, "off"),
                sub("more", inner),
                MenuItem::Separator,
                act(n + 10 * (level + 1), "éa"),
            ]
        })
    };
    let mut items = items();
    items.push(sub("Deep", deep(100)));
    items.push(MenuItem::Submenu {
        label: "Locked".into(),
        items: vec![act(1999, "hidden")],
        enabled: false,
    });
    items.push(sub("Empty", vec![]));
    items.push(sub("Other", deep(200)));
    items
}

fn usable(item: &MenuItem) -> bool {
    matches!(
        item,
        MenuItem::Action { enabled: true, .. }
            | MenuItem::Check { enabled: true, .. }
            | MenuItem::Submenu { enabled: true, .. }
    )
}

fn check_invariants(m: &GlassMenu, ctx: &str) {
    let panels = m.panels();
    assert_eq!(m.is_open(), !panels.is_empty(), "{ctx}");
    assert!(panels.len() <= 4, "{ctx}");
    for (depth, p) in panels.iter().enumerate() {
        if let Some(i) = p.highlighted {
            assert!(
                usable(&p.items[i]),
                "unusable highlight {i} at {depth}: {ctx}"
            );
        }
        if let Some(child) = panels.get(depth + 1) {
            let open = &p.items[p.highlighted.expect(ctx)];
            assert!(
                matches!(open, MenuItem::Submenu { items, .. } if items.as_slice() == child.items),
                "{ctx}"
            );
        }
    }
    let any = panels.iter().any(|p| p.highlighted.is_some());
    assert_eq!(m.lenses().len(), panels.len() + usize::from(any), "{ctx}");
}

#[test]
fn random_input_keeps_the_menu_consistent() {
    use KeyCode::{Char, Down, End, Enter, Escape, Home, Left, Right, Space, Tab, Up};
    let keys = [
        Up,
        Down,
        Left,
        Right,
        Right,
        Down,
        Home,
        End,
        Enter,
        Space,
        Escape,
        Tab,
        Char('é'),
        Char('m'),
    ];
    let areas = [
        screen(),
        UiRect::new(0.0, 0.0, 230.0, 200.0),
        UiRect::new(50.0, 50.0, 90.0, 40.0),
    ];
    let mut seed: u64 = 7;
    let mut rand = move |n: u64| {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (seed >> 33) % n
    };
    let (mut activated, mut closed, mut deepest, mut events) = (0, 0, 0, 0);
    for run in 0..600 {
        let within = areas[run % areas.len()];
        let mut m = GlassMenu::new(tree(), H, W);
        let mut last = [0.0, 0.0];
        for step in 0..300 {
            if !m.is_open() {
                let at = [rand(800) as f32, rand(600) as f32];
                m.open_at(at, within);
                last = at;
            }
            // Mostly near the deepest panel, so that submenus are reached.
            let near = m.panels().last().map(|p| p.bounds).unwrap();
            let x = if rand(4) == 0 {
                rand(800) as f32
            } else {
                near.x - 60.0 + rand(220) as f32
            };
            let y = if rand(4) == 0 {
                last[1]
            } else {
                near.y - 20.0 + rand(near.height as u64 + 40) as f32
            };
            let ctx = format!("run {run} step {step} at {x} {y}");
            let out = match rand(12) {
                0..=2 => {
                    last = [x, y];
                    mv(&mut m, x, y)
                }
                3 => up(&mut m, x, y),
                4 if rand(5) == 0 => down(&mut m, x, y),
                5 if rand(3) == 0 => m.on_pointer(PointerEvent::Leave),
                6 | 7 => {
                    m.step([0.016, 0.1, 0.25, 1.0][rand(4) as usize]);
                    MenuEvent::Nothing
                }
                _ => m.on_key(keys[rand(keys.len() as u64) as usize]),
            };
            events += 1;
            match out {
                MenuEvent::Activated(id) => {
                    assert!(id < 1000, "disabled id {id}: {ctx}");
                    assert!(!m.is_open(), "{ctx}");
                    activated += 1;
                }
                MenuEvent::Closed => {
                    assert!(!m.is_open(), "{ctx}");
                    closed += 1;
                }
                MenuEvent::Nothing => {}
            }
            check_invariants(&m, &ctx);
            deepest += usize::from(m.panels().len() == 4);
        }
    }
    assert_eq!(events, 180_000);
    assert!(
        activated > 100 && closed > 100 && deepest > 100,
        "{activated} {closed} {deepest}"
    );
}

#[test]
fn releasing_on_an_unusable_row_highlights_nothing() {
    for y in [35.0, 55.0] {
        let mut m = opened();
        down(&mut m, 50.0, y);
        up(&mut m, 50.0, y);
        assert_eq!(marks(&m), [None], "{y}");
        check_invariants(&m, "up");
    }
}

#[test]
fn going_back_to_the_parent_row_leaves_the_submenu_highlight() {
    let mut m = aiming(0.0, [50.0, 85.0]);
    mv(&mut m, 150.0, 115.0);
    assert_eq!(marks(&m), [Some(3), Some(1)]);
    mv(&mut m, 60.0, 85.0);
    assert_eq!(marks(&m), [Some(3), None]);
    for _ in 0..100 {
        m.step(0.016);
    }
    assert_eq!(m.lenses()[2].y, 70.0);
}

#[test]
fn moving_along_the_edge_of_a_flipped_submenu_is_not_aiming() {
    // The submenu opens to the left; x 700 is the edge it shares with the root.
    let mut m = aiming(700.0, [0.0, 85.0]);
    mv(&mut m, 700.0, 145.0);
    assert_eq!(marks(&m), [Some(5)]);
}

/// The oracle is a ray: the move is held when, carried on, it crosses the
/// submenu's near edge between its corners.
#[test]
fn every_diagonal_move_is_judged_like_a_ray_to_the_near_edge() {
    let (mut held, mut dropped) = (0, 0);
    for root in [0.0f32, 700.0] {
        let edge = if root == 0.0 { 100.0 } else { 700.0 };
        for from_x in [5.0f32, 30.0, 50.0, 80.0, 95.0] {
            for to_x in [2.0f32, 20.0, 45.0, 55.0, 75.0, 98.0] {
                for to_y in [5.0f32, 45.0, 103.0, 112.0, 128.0, 135.0, 158.0] {
                    let from = [root + from_x, 85.0];
                    let to = [root + to_x, to_y];
                    let mut m = aiming(root, [from_x, 85.0]);
                    mv(&mut m, to[0], to[1]);
                    let t = (edge - from[0]) / (to[0] - from[0]);
                    let cross = from[1] + t * (to[1] - from[1]);
                    let want = t >= 1.0 && (70.0..=160.0).contains(&cross);
                    let got = m.panels().len() == 2 && marks(&m)[0] == Some(3);
                    assert_eq!(got, want, "{from:?} -> {to:?}");
                    if want {
                        held += 1;
                    } else {
                        dropped += 1;
                    }
                }
            }
        }
    }
    assert!(held > 50 && dropped > 50, "{held} {dropped}");
}

#[test]
fn the_rest_is_the_same_at_every_frame_rate() {
    for (hz, frames) in [(30, 6), (60, 12), (144, 29), (240, 48)] {
        let mut m = opened();
        mv(&mut m, 50.0, 85.0);
        for frame in 1..=frames {
            assert_eq!(m.panels().len(), 1, "{hz} Hz frame {frame}");
            m.step(1.0 / hz as f32);
        }
        assert_eq!(m.panels().len(), 2, "{hz} Hz");
    }
}

#[test]
fn letters_outside_ascii_match_in_either_case() {
    let mut m = GlassMenu::new(vec![act(1, "a"), act(2, "Éditer"), act(3, "écrire")], H, W);
    m.open_at([0.0, 0.0], screen());
    for (c, want) in [('é', 1), ('É', 2), ('é', 1), ('A', 0)] {
        m.on_key(KeyCode::Char(c));
        assert_eq!(marks(&m), [Some(want)], "{c}");
    }
}
