//! `GlassSidebar` getters: `mode` and `is_hover_expanded` give the state that sets the width.

use SidebarMode::{Compact, Expanded, Hidden};
use vitrum::KeyCode;
use vitrum::components::{GlassSidebar, PointerEvent, SidebarMode};

#[derive(Debug, Clone, Copy)]
enum Act {
    Set(SidebarMode),
    Toggle,
    Key(KeyCode),
    Pointer(PointerEvent),
}

const fn at(x: f32, y: f32) -> Act {
    Act::Pointer(PointerEvent::Move { x, y })
}

const LEAVE: Act = Act::Pointer(PointerEvent::Leave);
const INSIDE: Act = at(20.0, 100.0);

/// Lets the spring come to rest and checks that the width is the one the getters describe.
fn check(sb: &mut GlassSidebar, mode: SidebarMode, hover: bool, context: &str) {
    assert_eq!(
        (sb.mode(), sb.is_hover_expanded()),
        (mode, hover),
        "{context}"
    );
    for _ in 0..600 {
        sb.step(1.0 / 60.0);
    }
    assert_eq!(
        (sb.mode(), sb.is_hover_expanded()),
        (mode, hover),
        "{context}"
    );
    let width = match (mode, hover) {
        (Hidden, _) => 0.0,
        (Compact, false) => 48.0,
        (Compact, true) | (Expanded, _) => 220.0,
    };
    assert!((sb.current_width() - width).abs() < 0.5, "{context}");
}

#[test]
fn getters_follow_every_way_of_changing_the_sidebar() {
    let cases: &[(&[Act], SidebarMode, bool)] = &[
        (&[], Compact, false),
        (&[Act::Set(Hidden)], Hidden, false),
        (&[Act::Set(Expanded)], Expanded, false),
        (&[Act::Toggle], Expanded, false),
        (&[Act::Toggle, Act::Toggle], Compact, false),
        (&[Act::Set(Hidden), Act::Toggle], Compact, false),
        (&[Act::Key(KeyCode::Enter)], Expanded, false),
        (&[Act::Key(KeyCode::Space)], Expanded, false),
        (&[Act::Key(KeyCode::Right)], Expanded, false),
        (&[Act::Key(KeyCode::Left)], Compact, false),
        (
            &[Act::Set(Expanded), Act::Key(KeyCode::Left)],
            Compact,
            false,
        ),
        (&[Act::Set(Hidden), Act::Key(KeyCode::Left)], Hidden, false),
        (
            &[Act::Set(Hidden), Act::Key(KeyCode::Right)],
            Compact,
            false,
        ),
        (&[INSIDE], Compact, true),
        // The hovered rail is wide, so it keeps a point the narrow one would miss.
        (&[INSIDE, at(200.0, 100.0)], Compact, true),
        (&[at(200.0, 100.0)], Compact, false),
        (&[INSIDE, at(500.0, 100.0)], Compact, false),
        (&[INSIDE, LEAVE], Compact, false),
        (&[LEAVE], Compact, false),
        (&[at(f32::NAN, 100.0)], Compact, false),
        (
            &[INSIDE, at(f32::INFINITY, f32::NEG_INFINITY)],
            Compact,
            false,
        ),
        (&[INSIDE, Act::Set(Compact)], Compact, true),
        (&[INSIDE, Act::Set(Expanded)], Expanded, false),
        (&[INSIDE, Act::Set(Hidden)], Hidden, false),
        (&[INSIDE, Act::Toggle], Expanded, false),
        (&[INSIDE, Act::Key(KeyCode::Right)], Expanded, false),
        (&[INSIDE, Act::Key(KeyCode::Left)], Compact, true),
        (&[Act::Set(Expanded), INSIDE], Expanded, false),
        (&[Act::Set(Hidden), INSIDE], Hidden, false),
    ];
    for &(acts, mode, hover) in cases {
        let mut sb = GlassSidebar::new(0.0, 0.0, 600.0, 48.0, 220.0);
        for &act in acts {
            match act {
                Act::Set(next) => sb.set_mode(next),
                Act::Toggle => sb.toggle(),
                Act::Key(key) => sb.on_key(key),
                Act::Pointer(event) => sb.on_pointer(event),
            }
        }
        check(&mut sb, mode, hover, &format!("{acts:?}"));
    }
}

#[test]
fn hostile_sizes_start_compact_and_not_hovered() {
    for v in [
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
        f32::MAX,
        -1.0,
        0.0,
    ] {
        let sb = GlassSidebar::new(v, v, v, v, v);
        assert_eq!((sb.mode(), sb.is_hover_expanded()), (Compact, false), "{v}");
    }
}
