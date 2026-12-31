//! Keyboard control of `GlassSidebar`: every key equals the matching public pointer-side call.

use vitrum::KeyCode;
use vitrum::components::{GlassSidebar, PointerEvent, SidebarMode};

#[derive(Debug, Clone, Copy)]
enum Start {
    Hidden,
    Compact,
    Hovered,
    Expanded,
    MidAnimation,
}

const STARTS: [Start; 5] = [
    Start::Hidden,
    Start::Compact,
    Start::Hovered,
    Start::Expanded,
    Start::MidAnimation,
];

const KEYS: [KeyCode; 17] = [
    KeyCode::Enter,
    KeyCode::Space,
    KeyCode::Left,
    KeyCode::Right,
    KeyCode::Up,
    KeyCode::Down,
    KeyCode::Tab,
    KeyCode::Escape,
    KeyCode::Backspace,
    KeyCode::Home,
    KeyCode::End,
    KeyCode::PageUp,
    KeyCode::PageDown,
    KeyCode::Delete,
    KeyCode::Char(' '),
    KeyCode::Char('h'),
    KeyCode::Char('\n'),
];

fn settle(sb: &mut GlassSidebar) {
    for _ in 0..180 {
        sb.step(1.0 / 60.0);
    }
}

fn hover(sb: &mut GlassSidebar) {
    sb.on_pointer(PointerEvent::Move { x: 20.0, y: 100.0 });
}

fn build(start: Start) -> (GlassSidebar, SidebarMode) {
    let mut sb = GlassSidebar::new(0.0, 0.0, 600.0, 48.0, 220.0);
    let mode = match start {
        Start::Hidden => SidebarMode::Hidden,
        Start::Compact | Start::Hovered => SidebarMode::Compact,
        Start::Expanded | Start::MidAnimation => SidebarMode::Expanded,
    };
    sb.set_mode(mode);
    if let Start::Hovered = start {
        hover(&mut sb);
    }
    if let Start::MidAnimation = start {
        sb.step(1.0 / 60.0);
    } else {
        settle(&mut sb);
    }
    (sb, mode)
}

fn pointer_side(sb: &mut GlassSidebar, mode: SidebarMode, key: KeyCode) {
    use SidebarMode::{Compact, Expanded, Hidden};
    match (key, mode) {
        (KeyCode::Enter | KeyCode::Space, _) => sb.toggle(),
        (KeyCode::Right, Hidden) => sb.set_mode(Compact),
        (KeyCode::Right, Compact) => sb.set_mode(Expanded),
        (KeyCode::Left, Expanded) => sb.set_mode(Compact),
        _ => {}
    }
}

#[test]
fn every_key_equals_the_matching_public_call_now_and_later() {
    for start in STARTS {
        for key in KEYS {
            let (mut sb, mode) = build(start);
            let (mut twin, _) = build(start);
            sb.on_key(key);
            pointer_side(&mut twin, mode, key);
            let same = |a: &GlassSidebar, b: &GlassSidebar, when: &str| {
                assert_eq!(
                    format!("{a:?}"),
                    format!("{b:?}"),
                    "{start:?} {key:?} {when}"
                );
            };
            same(&sb, &twin, "at once");
            for event in [
                PointerEvent::Leave,
                PointerEvent::Move { x: 20.0, y: 100.0 },
            ] {
                sb.on_pointer(event);
                twin.on_pointer(event);
                same(&sb, &twin, "after pointer");
            }
            settle(&mut sb);
            settle(&mut twin);
            same(&sb, &twin, "settled");
            let w = sb.current_width();
            assert!(
                [0.0, 48.0, 220.0].iter().any(|t| (w - t).abs() < 0.5),
                "{start:?} {key:?} width {w}"
            );
        }
    }
}

#[test]
fn a_key_that_changes_nothing_starts_no_animation() {
    for (start, key) in [
        (Start::Expanded, KeyCode::Right),
        (Start::Compact, KeyCode::Left),
        (Start::Hovered, KeyCode::Left),
        (Start::Hidden, KeyCode::Left),
        (Start::Compact, KeyCode::Tab),
        (Start::Expanded, KeyCode::Escape),
    ] {
        let (mut sb, _) = build(start);
        let before = sb.current_width();
        sb.on_key(key);
        assert!(!sb.step(1.0 / 60.0), "{start:?} {key:?}");
        assert!(
            (sb.current_width() - before).abs() < 0.5,
            "{start:?} {key:?}"
        );
    }
}

#[test]
fn left_never_hides_and_bad_input_never_panics() {
    let n = f32::NAN;
    for mut sb in [
        GlassSidebar::new(n, n, n, n, n),
        GlassSidebar::new(0.0, 0.0, -1.0, f32::INFINITY, 0.0),
    ] {
        for key in KEYS.into_iter().chain([KeyCode::Left; 4]) {
            sb.on_key(key);
            sb.step(n);
            sb.step(1.0 / 60.0);
        }
        settle(&mut sb);
        assert!(sb.lens_spec().is_some());
    }
}
