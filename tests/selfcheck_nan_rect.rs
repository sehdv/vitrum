//! A rectangle with a field that is not finite is never hit, and nothing panics.

use vitrum::components::{GlassStepper, PointerEvent, UiRect};

const FIELDS: [f32; 6] = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 0.0, -5.0, 40.0];
const HOSTILE: [f32; 8] = [
    f32::NAN,
    f32::INFINITY,
    f32::NEG_INFINITY,
    f32::MAX,
    f32::MIN,
    -5.0,
    0.0,
    20.0,
];

#[test]
fn every_field_combination_answers_without_panic() {
    for x in FIELDS {
        for y in FIELDS {
            for width in FIELDS {
                for height in FIELDS {
                    let rect = UiRect {
                        x,
                        y,
                        width,
                        height,
                    };
                    let finite = [x, y, width, height].iter().all(|v| v.is_finite());
                    let never = !finite || width <= 0.0 || height <= 0.0;
                    for px in HOSTILE {
                        for py in HOSTILE {
                            for radius in HOSTILE {
                                let hit = rect.hit_test(px, py, radius);
                                assert!(!(never && hit), "{rect:?} hit at {px} {py} r={radius}");
                            }
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn finite_rectangle_answers_are_unchanged() {
    let rect = UiRect::new(10.0, 20.0, 100.0, 40.0);
    // (point, hit with square corners, hit with radius 20)
    let cases = [
        ([60.0, 40.0], true, true),
        ([10.0, 20.0], true, false),
        ([110.0, 20.0], true, false),
        ([10.0, 60.0], true, false),
        ([110.0, 60.0], true, false),
        ([10.0, 40.0], true, true),
        ([110.0, 40.0], true, true),
        ([60.0, 20.0], true, true),
        ([60.0, 60.0], true, true),
        ([9.9, 40.0], false, false),
        ([110.1, 40.0], false, false),
        ([60.0, 19.9], false, false),
        ([60.0, 60.1], false, false),
    ];
    for ([px, py], square, round) in cases {
        for radius in [0.0, -5.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(
                rect.hit_test(px, py, radius),
                square,
                "{px} {py} r={radius}"
            );
        }
        for radius in [20.0, 1000.0, f32::MAX] {
            assert_eq!(rect.hit_test(px, py, radius), round, "{px} {py} r={radius}");
        }
    }
}

#[test]
fn stepper_press_with_non_finite_bounds_does_nothing() {
    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        for field in 0..4 {
            let mut v = [0.0, 0.0, 100.0, 40.0];
            v[field] = bad;
            let [x, y, width, height] = v;
            for bounds in [
                UiRect {
                    x,
                    y,
                    width,
                    height,
                },
                UiRect {
                    x: 0.0,
                    y: 0.0,
                    width: bad,
                    height: bad,
                },
            ] {
                let mut stepper = GlassStepper::new(bounds, 5, 0, 10, 1);
                let down = PointerEvent::Down { x: 75.0, y: 20.0 };
                assert_eq!(stepper.on_pointer(down), None, "{bounds:?}");
            }
        }
    }
}

/// Plain geometry: inside the box and, within a corner, inside that corner's circle.
#[test]
fn finite_rectangles_match_plain_geometry_over_a_grid() {
    let rects = [
        (10.0, 20.0, 100.0, 40.0),
        (-50.0, -30.0, 60.0, 60.0),
        (0.0, 0.0, 8.0, 90.0),
    ];
    let mut cases = 0;
    for (x, y, width, height) in rects {
        let rect = UiRect {
            x,
            y,
            width,
            height,
        };
        let (hw, hh) = (0.5 * width, 0.5 * height);
        for radius in [0.0_f32, 4.0, 10.0, 1000.0] {
            let r = radius.min(hw).min(hh);
            for i in -5..(width as i32 + 5) {
                for j in -5..(height as i32 + 5) {
                    let (px, py) = (x + i as f32 + 0.5, y + j as f32 + 0.5);
                    let (ax, ay) = ((px - x - hw).abs(), (py - y - hh).abs());
                    let corner = (ax - (hw - r)).max(0.0).hypot((ay - (hh - r)).max(0.0));
                    if r > 0.0 && (corner - r).abs() < 0.01 {
                        continue;
                    }
                    let inside = ax <= hw && ay <= hh && corner <= r;
                    assert_eq!(
                        rect.hit_test(px, py, radius),
                        inside,
                        "{rect:?} at {px} {py} r={radius}"
                    );
                    cases += 1;
                }
            }
        }
    }
    assert!(cases > 40_000, "only {cases} cases ran");
}

#[test]
fn extreme_finite_fields_do_not_panic() {
    let extremes = [
        f32::MAX,
        f32::MIN,
        f32::MIN_POSITIVE,
        f32::from_bits(1),
        -0.0,
        0.0,
        1.0e30,
        40.0,
    ];
    let mut cases = 0;
    for x in extremes {
        for y in extremes {
            for width in extremes {
                for height in extremes {
                    let rect = UiRect {
                        x,
                        y,
                        width,
                        height,
                    };
                    for p in extremes {
                        for radius in HOSTILE {
                            let hit = rect.hit_test(p, p, radius);
                            assert!(!(hit && (width <= 0.0 || height <= 0.0)), "{rect:?} {p}");
                            cases += 1;
                        }
                    }
                }
            }
        }
    }
    assert_eq!(cases, 8 * 8 * 8 * 8 * 8 * 8);
}
