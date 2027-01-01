use vitrum::KeyCode;
use vitrum::components::{GlassRadialMenu, PointerEvent};

use KeyCode::{Down, Enter, Escape, Left, Right, Space, Up};

const UNUSED: [KeyCode; 7] = [
    KeyCode::Tab,
    KeyCode::Home,
    KeyCode::End,
    KeyCode::PageUp,
    KeyCode::PageDown,
    KeyCode::Delete,
    KeyCode::Backspace,
];

fn open(sectors: usize) -> GlassRadialMenu {
    let mut menu = GlassRadialMenu::new(24.0, 96.0, sectors);
    menu.open_at(200.0, 200.0);
    menu.step(0.15);
    menu
}

/// A point in the middle of sector `i` of `n`.
fn point(i: usize, n: usize) -> (f32, f32) {
    let a = (i as f32 + 0.5) * std::f32::consts::TAU / n as f32;
    (200.0 + 60.0 * a.cos(), 200.0 + 60.0 * a.sin())
}

fn lenses(menu: &GlassRadialMenu) -> Vec<[f32; 4]> {
    menu.lenses()
        .iter()
        .map(|l| [l.x, l.y, l.width, l.opacity])
        .collect()
}

#[test]
fn arrows_step_and_wrap() {
    for (asked, n) in [(0, 2), (2, 2), (4, 4), (6, 6), (12, 12), (99, 12)] {
        for (key, forward) in [(Right, true), (Down, true), (Left, false), (Up, false)] {
            let mut menu = open(asked);
            for step in 0..2 * n + 1 {
                assert_eq!(menu.on_key(key), None);
                let want = if forward { step % n } else { n - 1 - step % n };
                assert_eq!(menu.hovered_sector(), Some(want), "{key:?} {asked} {step}");
                assert_eq!(menu.lenses().len(), 2, "menu stays open");
            }
        }
    }
}

#[test]
fn arrows_continue_from_pointer_hover() {
    for (key, want) in [(Right, 0), (Down, 0), (Left, 4), (Up, 4)] {
        let mut menu = open(6);
        let (x, y) = point(5, 6);
        menu.on_pointer(PointerEvent::Move { x, y });
        menu.on_key(key);
        assert_eq!(menu.hovered_sector(), Some(want), "{key:?}");
        let mut other = open(6);
        let (x, y) = point(want, 6);
        other.on_pointer(PointerEvent::Move { x, y });
        assert_eq!(lenses(&menu), lenses(&other), "{key:?}");
    }
}

#[test]
fn choose_and_escape_match_the_pointer() {
    for key in [Enter, Space, Escape] {
        for i in 0..5 {
            let (mut menu, mut other) = (open(5), open(5));
            for _ in 0..=i {
                menu.on_key(Right);
            }
            let want = if key == Escape {
                other.close();
                None
            } else {
                let (x, y) = point(i, 5);
                other.on_pointer(PointerEvent::Up { x, y })
            };
            assert_eq!(menu.on_key(key), want, "{key:?} {i}");
            assert_eq!(menu.hovered_sector(), None);
            for _ in 0..3 {
                menu.step(0.03);
                other.step(0.03);
                assert_eq!(lenses(&menu), lenses(&other), "{key:?} {i}");
            }
        }
    }
}

#[test]
fn keys_that_do_nothing() {
    let all = [
        Right,
        Down,
        Left,
        Up,
        Enter,
        Space,
        Escape,
        KeyCode::Char(' '),
    ];
    let fresh = GlassRadialMenu::new(24.0, 96.0, 4);
    let mut escaped = open(4);
    escaped.on_key(Escape);
    let mut chosen = open(4);
    chosen.on_key(Right);
    assert_eq!(chosen.on_key(Enter), Some(0));
    for mut menu in [fresh, escaped, chosen] {
        let before = lenses(&menu);
        for key in all.into_iter().chain(UNUSED) {
            assert_eq!(menu.on_key(key), None, "closed {key:?}");
            assert_eq!(menu.hovered_sector(), None);
            assert_eq!(lenses(&menu), before);
        }
        menu.step(5.0);
        assert!(menu.lenses().is_empty(), "no reopening");
        menu.open_at(200.0, 200.0);
        assert_eq!(menu.hovered_sector(), None);
    }

    // Open: Enter and Space need a highlight, unused keys change nothing.
    for highlighted in [false, true] {
        let mut menu = open(4);
        if highlighted {
            menu.on_key(Right);
        }
        let (hover, before) = (menu.hovered_sector(), lenses(&menu));
        let mut keys = UNUSED.to_vec();
        keys.push(KeyCode::Char('a'));
        if !highlighted {
            keys.extend([Enter, Space]);
        }
        for key in keys {
            assert_eq!(menu.on_key(key), None, "{key:?}");
            assert_eq!(menu.hovered_sector(), hover, "{key:?}");
            assert_eq!(lenses(&menu), before, "{key:?}");
        }
    }
}
