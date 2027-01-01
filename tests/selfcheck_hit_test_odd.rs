//! `UiRect::hit_test` on rectangles written as literals, whose fields may be any `f32`.

use vitrum::components::{
    GlassPillInput, GlassTextArea, GlassToggleGroup, PointerEvent, TextLayout, UiRect,
};
use vitrum::sdf_rounded_box;

const ODD: [f32; 12] = [
    f32::NAN,
    -f32::NAN,
    f32::INFINITY,
    f32::NEG_INFINITY,
    -f32::MAX,
    -50.0,
    -0.0,
    0.0,
    f32::from_bits(1),
    0.5,
    300.0,
    f32::MAX,
];

/// `hit_test` as it was before NaN fields were refused.
fn old(r: UiRect, px: f32, py: f32, radius: f32) -> bool {
    if !px.is_finite() || !py.is_finite() || r.width <= 0.0 || r.height <= 0.0 {
        return false;
    }
    let half = [0.5 * r.width, 0.5 * r.height];
    let radius = if radius.is_finite() { radius } else { 0.0 };
    let radius = radius.clamp(0.0, half[0].min(half[1]));
    let c = r.center();
    sdf_rounded_box([px - c[0], py - c[1]], half, radius, 2.0) <= 0.0
}

/// Every rectangle whose four fields come from `ODD`.
fn odd_rects() -> impl Iterator<Item = UiRect> {
    let n = ODD.len();
    (0..n.pow(4)).map(move |i| UiRect {
        x: ODD[i % n],
        y: ODD[i / n % n],
        width: ODD[i / n / n % n],
        height: ODD[i / n / n / n],
    })
}

fn has_nan(r: UiRect) -> bool {
    [r.x, r.y, r.width, r.height].iter().any(|v| v.is_nan())
}

#[test]
fn odd_fields_never_panic_and_nan_is_never_hit() {
    let mut ran = 0_u64;
    for r in odd_rects() {
        for radius in ODD {
            for px in ODD {
                for py in ODD {
                    ran += 1;
                    let hit = r.hit_test(px, py, radius);
                    let want = !has_nan(r) && old(r, px, py, radius);
                    assert_eq!(hit, want, "{r:?} at ({px}, {py}), radius {radius}");
                }
            }
        }
    }
    assert_eq!(ran, 12_u64.pow(7));
}

#[test]
fn one_nan_field_is_no_hit_where_the_rest_would_hit() {
    let good = UiRect::new(0.0, 0.0, 100.0, 40.0);
    assert!(good.hit_test(50.0, 20.0, 8.0));
    for nan in [f32::NAN, -f32::NAN, f32::from_bits(0x7f80_0001)] {
        for r in [
            UiRect { x: nan, ..good },
            UiRect { y: nan, ..good },
            UiRect { width: nan, ..good },
            UiRect {
                height: nan,
                ..good
            },
        ] {
            assert!(!r.hit_test(50.0, 20.0, 8.0), "{r:?}");
        }
    }
}

#[test]
fn rectangles_from_new_answer_as_before() {
    let mut seed = 0x9e37_79b9_u32;
    let mut next = move || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed
    };
    let mut hits = 0;
    for i in 0..20_000 {
        // Half the cases use any bit pattern, half use sizes a window can have.
        let mut value = || match i % 2 {
            0 => f32::from_bits(next()),
            _ => (next() % 4000) as f32 * 0.25 - 100.0,
        };
        let r = UiRect::new(value(), value(), value(), value());
        let radius = value();
        let c = r.center();
        let xs = [r.x, c[0], r.x + r.width, r.x + 1.0, value()];
        let ys = [r.y, c[1], r.y + r.height, r.y + 1.0, value()];
        for px in xs {
            for py in ys {
                let want = old(r, px, py, radius);
                assert_eq!(
                    r.hit_test(px, py, radius),
                    want,
                    "{r:?} ({px}, {py}) {radius}"
                );
                hits += usize::from(want);
            }
        }
    }
    assert!(
        hits > 10_000,
        "only {hits} hits, so the points miss too often"
    );
}

#[test]
fn finite_literals_answer_as_before_and_infinite_ones_are_never_hit() {
    let mut seed = 0x2545_f491_u32;
    let mut next = move || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed
    };
    let (mut ran, mut hits) = (0, 0);
    for i in 0..200_000 {
        // Negative and infinite fields occur, which `UiRect::new` never makes.
        let mut value = || match (i % 2, next()) {
            (0, bits) => f32::from_bits(bits),
            (_, n) if n % 16 == 0 => f32::INFINITY.copysign((n % 32) as f32 - 8.0),
            (_, n) => (n % 4000) as f32 * 0.25 - 100.0,
        };
        let r = UiRect {
            x: value(),
            y: value(),
            width: value(),
            height: value(),
        };
        if has_nan(r) {
            continue;
        }
        let radius = value();
        let c = r.center();
        for (px, py) in [
            (c[0], c[1]),
            (r.x, r.y),
            (value(), value()),
            (r.x + 1.0, c[1]),
        ] {
            // An infinite rectangle has no real size either and is never hit.
            let finite = [r.x, r.y, r.width, r.height].iter().all(|v| v.is_finite());
            let want = finite && old(r, px, py, radius);
            assert_eq!(
                r.hit_test(px, py, radius),
                want,
                "{r:?} ({px}, {py}) {radius}"
            );
            ran += 1;
            hits += usize::from(want);
        }
    }
    assert!(ran > 500_000 && hits > 20_000, "ran {ran}, hit {hits}");
}

struct Flat;

impl TextLayout for Flat {
    fn caret(&self, _: usize) -> UiRect {
        UiRect::new(0.0, 0.0, 1.0, 20.0)
    }
    fn offset_at(&self, _: [f32; 2]) -> usize {
        0
    }
    fn height(&self) -> f32 {
        20.0
    }
}

/// Every choice of one or more of the four fields being NaN.
fn nan_rects() -> impl Iterator<Item = UiRect> {
    (1..16).map(|mask| {
        let field = |bit: u32, good: f32| if mask & bit == 0 { good } else { f32::NAN };
        UiRect {
            x: field(1, 0.0),
            y: field(2, 0.0),
            width: field(4, 100.0),
            height: field(8, 40.0),
        }
    })
}

#[test]
fn a_press_on_a_component_with_a_nan_bound_is_a_press_outside() {
    let mut ran = 0;
    for b in nan_rects() {
        let (x, y) = (50.0, 20.0);
        let events = [
            PointerEvent::Move { x, y },
            PointerEvent::Down { x, y },
            PointerEvent::Move { x, y },
            PointerEvent::Up { x, y },
            PointerEvent::Leave,
        ];
        let mut group = GlassToggleGroup::new(b, 3);
        let mut pill = GlassPillInput::new(b, 10);
        let mut area = GlassTextArea::new(b, 10);
        pill.set_focused(true);
        area.set_focused(true);
        for event in events {
            assert_eq!(group.on_pointer(event), None, "{b:?} {event:?}");
            pill.on_pointer(event);
            area.on_pointer(event, false, &Flat);
        }
        area.step(0.01);
        assert!((0..3).all(|i| !group.is_on(i)), "{b:?}");
        assert!(!pill.on_pointer(PointerEvent::Leave), "{b:?}");
        // The text area repairs its bounds, so a press inside what is left counts.
        let repaired = UiRect::new(b.x, b.y, b.width, b.height);
        assert_eq!(area.caret_visible(), repaired.hit_test(x, y, 0.0), "{b:?}");
        ran += 1;
    }
    assert_eq!(ran, 15);
}
