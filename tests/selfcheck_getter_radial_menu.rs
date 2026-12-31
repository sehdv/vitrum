//! `is_open` and `count` of the radial menu give what the control itself uses.

use vitrum::KeyCode;
use vitrum::components::{GlassRadialMenu, PointerEvent};

#[test]
fn count_is_the_number_of_sectors_the_keys_walk() {
    let table = [
        (0, 2),
        (1, 2),
        (2, 2),
        (5, 5),
        (12, 12),
        (13, 12),
        (usize::MAX, 12),
    ];
    for (asked, want) in table {
        let mut menu = GlassRadialMenu::new(24.0, 96.0, asked);
        assert_eq!(menu.count(), want, "closed, {asked}");
        menu.open_at(200.0, 200.0);
        menu.on_key(KeyCode::Left);
        assert_eq!(menu.hovered_sector(), Some(want - 1), "last, {asked}");
        menu.on_key(KeyCode::Right);
        assert_eq!(menu.hovered_sector(), Some(0), "wraps, {asked}");
        for _ in 0..want {
            menu.on_key(KeyCode::Down);
        }
        assert_eq!(menu.hovered_sector(), Some(0), "full turn, {asked}");
        menu.step(f32::NAN);
        menu.close();
        assert_eq!(menu.count(), want, "after close, {asked}");
    }
}

#[test]
fn is_open_is_whether_input_is_taken() {
    type Action = fn(&mut GlassRadialMenu);
    // Each action runs on a menu opened at (200, 200) with sector 0 highlighted.
    let table: [(&str, Action, bool); 14] = [
        ("nothing", |_| {}, true),
        ("close", GlassRadialMenu::close, false),
        ("reopen", |m| m.open_at(f32::NAN, f32::INFINITY), true),
        ("escape", |m| _ = m.on_key(KeyCode::Escape), false),
        ("enter", |m| _ = m.on_key(KeyCode::Enter), false),
        ("space", |m| _ = m.on_key(KeyCode::Space), false),
        ("arrow", |m| _ = m.on_key(KeyCode::Right), true),
        ("other key", |m| _ = m.on_key(KeyCode::Tab), true),
        (
            "move",
            |m| _ = m.on_pointer(PointerEvent::Move { x: 250.0, y: 210.0 }),
            true,
        ),
        (
            "down outside",
            |m| _ = m.on_pointer(PointerEvent::Down { x: 9e9, y: 9e9 }),
            true,
        ),
        ("leave", |m| _ = m.on_pointer(PointerEvent::Leave), true),
        (
            "up on a sector",
            |m| _ = m.on_pointer(PointerEvent::Up { x: 250.0, y: 210.0 }),
            false,
        ),
        (
            "up with NaN",
            |m| {
                _ = m.on_pointer(PointerEvent::Up {
                    x: f32::NAN,
                    y: f32::NAN,
                })
            },
            false,
        ),
        ("step", |m| _ = m.step(10.0), true),
    ];
    for (name, action, want) in table {
        let mut menu = GlassRadialMenu::new(24.0, 96.0, 4);
        assert!(!menu.is_open(), "new");
        menu.open_at(200.0, 200.0);
        menu.on_key(KeyCode::Right);
        action(&mut menu);
        assert_eq!(menu.is_open(), want, "{name}");
        // A closed menu ignores keys; an open one highlights a sector.
        menu.on_key(KeyCode::Right);
        assert_eq!(menu.hovered_sector().is_some(), want, "{name}, then a key");
    }
}
