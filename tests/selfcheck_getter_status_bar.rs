//! `GlassStatusBar::count` must give the number of pills the control itself uses.

use std::collections::BTreeSet;

use vitrum::KeyCode;
use vitrum::components::{GlassStatusBar, PointerEvent, StatusSlot, UiRect};

use StatusSlot::{Center, Left, Right};

/// A name, the bounds, and the slot and width of every pill.
type Case<'a> = (&'a str, UiRect, &'a [(StatusSlot, f32)]);

/// Keys walk every pill the control has: the set reached is exactly `0..count`.
fn reachable(bar: &GlassStatusBar) -> BTreeSet<usize> {
    let mut bar = bar.clone();
    bar.on_key(KeyCode::Home);
    let mut seen = BTreeSet::new();
    for _ in 0..=bar.count() {
        seen.extend(bar.on_key(KeyCode::Enter));
        bar.on_key(KeyCode::Right);
    }
    seen
}

#[test]
fn count_is_the_number_of_pills_under_every_method() {
    let wide = UiRect::new(0.0, 0.0, 600.0, 32.0);
    let zero = UiRect::new(0.0, 0.0, 0.0, 0.0);
    let nan = UiRect::new(f32::NAN, f32::NAN, f32::NAN, f32::NAN);
    let huge = UiRect::new(f32::MAX, f32::MAX, f32::INFINITY, f32::INFINITY);
    let cases: [Case; 7] = [
        ("empty", wide, &[]),
        ("empty, nan bounds", nan, &[]),
        ("one", wide, &[(Center, 80.0)]),
        (
            "mixed",
            wide,
            &[(Right, 90.0), (Left, 80.0), (Center, 100.0), (Left, 40.0)],
        ),
        (
            "hostile widths",
            wide,
            &[(Left, f32::NAN), (Left, -1.0), (Right, f32::INFINITY)],
        ),
        (
            "zero bounds",
            zero,
            &[(Left, 0.0), (Center, 0.0), (Right, 0.0)],
        ),
        ("huge bounds", huge, &[(Left, f32::MAX), (Right, f32::MAX)]),
    ];
    let events = [f32::NAN, -1.0, 0.0, 40.0, 300.0, 560.0, f32::INFINITY]
        .into_iter()
        .flat_map(|x| {
            [
                PointerEvent::Move { x, y: 16.0 },
                PointerEvent::Down { x, y: 16.0 },
                PointerEvent::Up { x, y: 16.0 },
                PointerEvent::Leave,
            ]
        })
        .collect::<Vec<_>>();
    let keys = [
        KeyCode::Home,
        KeyCode::End,
        KeyCode::Left,
        KeyCode::Right,
        KeyCode::Enter,
        KeyCode::Space,
        KeyCode::Escape,
    ];

    for (name, bounds, pills) in cases {
        let mut bar = GlassStatusBar::new(bounds);
        assert_eq!(bar.count(), 0, "{name}: new");
        for (n, &(slot, width)) in pills.iter().enumerate() {
            assert_eq!(bar.push_pill(slot, width), n, "{name}: index");
            assert_eq!(bar.count(), n + 1, "{name}: after push");
        }
        let n = pills.len();
        assert_eq!(reachable(&bar), (0..n).collect(), "{name}: keys");

        for &event in &events {
            let hit = bar.on_pointer(event);
            assert!(hit.is_none_or(|i| i < bar.count()), "{name}: {event:?}");
            assert_eq!(bar.count(), n, "{name}: {event:?}");
        }
        for key in keys {
            let hit = bar.on_key(key);
            assert!(hit.is_none_or(|i| i < bar.count()), "{name}: {key:?}");
            assert!(
                bar.hovered().is_none_or(|i| i < bar.count()),
                "{name}: {key:?}"
            );
            assert_eq!(bar.count(), n, "{name}: {key:?}");
        }
        for dt in [0.0, 0.016, -1.0, f32::NAN, f32::INFINITY, f32::MAX] {
            bar.step(dt);
            assert_eq!(bar.count(), n, "{name}: step {dt}");
        }
        assert_eq!(bar.clone().count(), n, "{name}: clone");
    }
}
