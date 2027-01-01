//! Insert on `GlassTabStrip` asks for a new tab, like a press on its + button.

use vitrum::KeyCode::{self, *};
use vitrum::components::{GlassTabStrip, PointerEvent, TabStripEvent, UiRect};
use vitrum::{Modifiers, Shortcut, ShortcutRegistry};

const DT: f32 = 1.0 / 60.0;
const ADD: Option<TabStripEvent> = Some(TabStripEvent::AddRequested);
const OTHER_KEYS: [KeyCode; 11] = [
    Up,
    Down,
    Enter,
    Space,
    Escape,
    Tab,
    Backspace,
    PageUp,
    PageDown,
    Char('a'),
    Char('+'),
];

fn strip(width: f32, count: usize, active: usize) -> GlassTabStrip {
    let mut s = GlassTabStrip::new(UiRect::new(10.0, 5.0, width, 36.0), count, 120.0);
    for _ in 0..active {
        s.on_key(Right);
    }
    assert_eq!(s.state(), (count.max(1), active));
    s
}

fn look(s: &GlassTabStrip) -> ((usize, usize), [u32; 5]) {
    let l = s.active_lens();
    let lens = [l.x, l.y, l.width, l.height, l.corner_radius];
    (s.state(), lens.map(f32::to_bits))
}

fn assert_same(a: &mut GlassTabStrip, b: &mut GlassTabStrip, case: &str) {
    assert_eq!(look(a), look(b), "{case}");
    for frame in 0..90 {
        assert_eq!(a.step(DT), b.step(DT), "{case}, frame {frame}");
        assert_eq!(look(a), look(b), "{case}, frame {frame}");
    }
}

/// Searches along the strip for the + button, which leaves the strip as it was.
fn press_plus(s: &mut GlassTabStrip) {
    for px in 0..1700 {
        let mut probe = s.clone();
        let down = PointerEvent::Down {
            x: 10.0 + px as f32,
            y: 23.0,
        };
        if probe.on_pointer(down) == ADD {
            *s = probe;
            return;
        }
    }
    panic!("no + button on the tab strip");
}

#[test]
fn insert_asks_for_a_tab_like_the_plus_button() {
    for width in [90.0, 200.0, 600.0, 1600.0_f32] {
        for count in [0usize, 1, 2, 3, 7, 40, 200] {
            let last = count.max(1) - 1;
            for active in [0, last / 2, last] {
                // 0 frames and 3 frames leave the lens mid-slide, 90 at rest.
                for frames in [0, 3, 90] {
                    let case = format!("width {width}, {active} of {count}, {frames} frames");
                    let mut keyed = strip(width, count, active);
                    for _ in 0..frames {
                        keyed.step(DT);
                    }
                    let mut clicked = keyed.clone();
                    let before = look(&keyed);
                    press_plus(&mut clicked);
                    for _ in 0..3 {
                        assert_eq!(keyed.on_key(Insert), ADD, "{case}");
                        assert_eq!(look(&keyed), before, "{case}");
                    }
                    assert_same(&mut keyed, &mut clicked, &case);
                }
            }
        }
    }
}

#[test]
fn insert_on_a_degenerate_tab_strip_changes_nothing() {
    for size in [0.0, -5.0, f32::NAN, f32::INFINITY, f32::MAX] {
        let mut s = GlassTabStrip::new(UiRect::new(size, size, size, size), 3, size);
        let mut twin = s.clone();
        assert_eq!(s.on_key(Insert), ADD, "{size}");
        assert_same(&mut s, &mut twin, &format!("size {size}"));
    }
}

#[test]
fn tab_strip_keys_keep_their_results_around_insert() {
    for count in 1usize..6 {
        for active in 0..count {
            let moved = |to: usize| (to != active).then_some(TabStripEvent::Selected(to));
            let closed = (count > 1).then_some(TabStripEvent::Closed(active));
            let reacting = [
                (Right, moved((active + 1) % count)),
                (Left, moved((active + count - 1) % count)),
                (Home, moved(0)),
                (End, moved(count - 1)),
                (Delete, closed),
            ];
            for (key, want) in reacting.into_iter().chain(OTHER_KEYS.map(|k| (k, None))) {
                let case = format!("{key:?} on {active} of {count}");
                let mut plain = strip(600.0, count, active);
                let mut after_insert = plain.clone();
                assert_eq!(after_insert.on_key(Insert), ADD, "{case}");
                assert_eq!(plain.on_key(key), want, "{case}");
                assert_eq!(after_insert.on_key(key), want, "{case}");
                if want.is_none() {
                    assert_eq!(plain.state(), (count, active), "{case}");
                }
                assert_same(&mut after_insert, &mut plain, &case);
            }
            let mut s = strip(600.0, count, active);
            assert_eq!(s.on_key(Insert), ADD);
            assert_eq!(s.add_tab(), count);
            assert_eq!(s.state(), (count + 1, count));
        }
    }
}

#[test]
fn insert_is_its_own_key_for_a_tab_shortcut() {
    let mut registry = ShortcutRegistry::new();
    registry.bind(Shortcut::new(Modifiers::NONE, Insert), "new tab");
    assert_eq!(registry.resolve(Modifiers::NONE, Insert), Some(&"new tab"));
    assert_eq!(registry.resolve(Modifiers::CTRL, Insert), None);
    let others = [Left, Right, Home, End, Delete];
    for key in others.into_iter().chain(OTHER_KEYS) {
        assert_ne!(key, Insert);
        assert_eq!(registry.resolve(Modifiers::NONE, key), None, "{key:?}");
    }
}
