//! The state `GlassSplitPane` tells a screen reader: `ratio`, `min_ratio`, `max_ratio`.

use vitrum::KeyCode;
use vitrum::components::{GlassSplitPane, PointerEvent, UiRect};

const MIN: f32 = 0.15;
const MAX: f32 = 0.85;

fn same(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-6
}

/// The getters are in range and agree with what `panes` draws.
fn check(p: &GlassSplitPane, bounds: UiRect, what: &str) {
    let (r, lo, hi) = (p.ratio(), p.min_ratio(), p.max_ratio());
    assert!(same(lo, MIN) && same(hi, MAX), "{what}: limits {lo} {hi}");
    assert!(r >= lo && r <= hi, "{what}: ratio {r}");
    if bounds.x.is_finite() && bounds.width.is_finite() && bounds.width > 0.0 {
        let drawn = p.panes().0.width / bounds.width;
        assert!((drawn - r).abs() < 1e-4, "{what}: drawn {drawn}, told {r}");
    }
}

#[test]
fn getters_give_what_the_control_uses() {
    let initials = [
        (f32::NAN, 0.5),
        (f32::INFINITY, 0.5),
        (f32::NEG_INFINITY, 0.5),
        (-5.0, MIN),
        (0.0, MIN),
        (MIN, MIN),
        (0.3, 0.3),
        (0.5, 0.5),
        (MAX, MAX),
        (1.0, MAX),
        (5.0, MAX),
        (f32::MAX, MAX),
    ];
    let bounds = [
        UiRect::new(20.0, 10.0, 1000.0, 500.0),
        UiRect::new(20.0, 10.0, 0.0, 500.0),
        UiRect::new(20.0, 10.0, -100.0, 500.0),
        UiRect::new(20.0, 10.0, f32::NAN, 500.0),
        UiRect::new(20.0, 10.0, f32::INFINITY, 500.0),
        UiRect::new(f32::NAN, f32::NAN, 1000.0, f32::NAN),
        UiRect::new(f32::INFINITY, 0.0, 1000.0, f32::INFINITY),
    ];
    let keys = [
        KeyCode::Right,
        KeyCode::Left,
        KeyCode::PageUp,
        KeyCode::PageDown,
        KeyCode::Home,
        KeyCode::End,
        KeyCode::Enter,
    ];
    let drags = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -1e9, 420.0, 1e9];

    for b in bounds {
        for (initial, want) in initials {
            let what = format!("bounds {b:?}, initial {initial}");
            let mut p = GlassSplitPane::new(b, initial);
            assert!(same(p.ratio(), want), "{what}: {}", p.ratio());
            check(&p, b, &what);
            let flat = b.width <= 0.0;

            for key in keys {
                let before = p.ratio();
                let moved = p.on_key(key);
                let now = moved.unwrap_or(before);
                assert!(same(p.ratio(), now), "{what}: {key:?}");
                if flat {
                    assert!(moved.is_none(), "{what}: {key:?} moved");
                } else if key == KeyCode::Home {
                    assert!(same(p.ratio(), p.min_ratio()), "{what}: Home");
                } else if key == KeyCode::End {
                    assert!(same(p.ratio(), p.max_ratio()), "{what}: End");
                }
                check(&p, b, &what);
            }

            let split_x = b.x + b.width * p.ratio();
            p.on_pointer(PointerEvent::Down { x: split_x, y: b.y });
            for x in drags {
                let before = p.ratio();
                let moved = p.on_pointer(PointerEvent::Move { x, y: b.y });
                assert!(same(p.ratio(), moved.unwrap_or(before)), "{what}: drag {x}");
                assert!(!flat || moved.is_none(), "{what}: drag {x} moved");
                check(&p, b, &what);
            }
            p.on_pointer(PointerEvent::Up { x: 0.0, y: 0.0 });

            let before = p.ratio();
            for dt in [0.0, 1.0 / 60.0, 10.0, f32::NAN, f32::INFINITY, -1.0] {
                p.step(dt);
                assert!(same(p.ratio(), before), "{what}: step {dt}");
                check(&p, b, &what);
            }
        }
    }
}
