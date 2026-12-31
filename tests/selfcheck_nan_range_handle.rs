//! A press on a range slider with a hostile track never puts NaN into a handle.

use vitrum::KeyCode;
use vitrum::components::{GlassRangeSlider, PointerEvent, UiRect};

const NAN: f32 = f32::NAN;
const INF: f32 = f32::INFINITY;
const FIELDS: [f32; 8] = [NAN, INF, -INF, 0.0, -50.0, f32::MAX, f32::MIN, 200.0];

fn raw(x: f32, y: f32, width: f32, height: f32) -> UiRect {
    UiRect {
        x,
        y,
        width,
        height,
    }
}

fn check(s: &GlassRangeSlider, case: &str) {
    let (low, high) = s.range();
    assert!(low.is_finite() && high.is_finite(), "{case}: {low} {high}");
    assert!(
        0.0 <= low && low <= high && high <= 1.0,
        "{case}: {low} {high}"
    );
    assert!(high - low >= s.min_gap() - 1e-5, "{case}: {low} {high}");
}

#[test]
fn a_press_on_a_nan_x_track_moves_the_handle_by_the_cleaned_track() {
    let mut s = GlassRangeSlider::new(raw(NAN, 10.0, 200.0, 8.0), 0.2, 0.8, 0.1);
    let got = s.on_pointer(PointerEvent::Down { x: 50.0, y: 14.0 });
    assert_eq!(got, Some((0.25, 0.8)));
    assert_eq!(s.range(), (0.25, 0.8));
}

#[test]
fn hostile_tracks_keep_the_range_valid_and_act_as_the_cleaned_track() {
    let xs = [NAN, -INF, INF, -12.0, 0.0, 50.0, 150.0, 212.0, f32::MAX];
    let ys = [NAN, 0.0, 14.0, -f32::MAX];
    for x in FIELDS {
        for y in FIELDS {
            for width in FIELDS {
                for height in FIELDS {
                    let hostile = GlassRangeSlider::new(raw(x, y, width, height), 0.2, 0.8, 0.1);
                    let cleaned =
                        GlassRangeSlider::new(UiRect::new(x, y, width, height), 0.2, 0.8, 0.1);
                    for px in xs {
                        for py in ys {
                            let case = format!("track {x} {y} {width} {height}, at {px} {py}");
                            let (mut a, mut b) = (hostile.clone(), cleaned.clone());
                            for event in [
                                PointerEvent::Down { x: px, y: py },
                                PointerEvent::Move { x: 180.0, y: py },
                                PointerEvent::Move { x: px, y: py },
                                PointerEvent::Up { x: px, y: py },
                                PointerEvent::Leave,
                            ] {
                                assert_eq!(a.on_pointer(event), b.on_pointer(event), "{case}");
                                check(&a, &case);
                            }
                            for key in [
                                KeyCode::End,
                                KeyCode::PageDown,
                                KeyCode::Space,
                                KeyCode::Home,
                                KeyCode::Right,
                            ] {
                                a.on_key(key);
                                check(&a, &case);
                            }
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn each_broken_field_is_read_as_zero() {
    // (track, press, range after it)
    let cases = [
        (raw(INF, 10.0, 200.0, 8.0), (50.0, 14.0), Some((0.25, 0.8))),
        (
            raw(-INF, 10.0, 200.0, 8.0),
            (150.0, 14.0),
            Some((0.2, 0.75)),
        ),
        (raw(20.0, NAN, 200.0, 8.0), (70.0, 0.0), Some((0.25, 0.8))),
        (raw(0.0, 10.0, 200.0, NAN), (50.0, 10.0), Some((0.25, 0.8))),
        (
            raw(0.0, 10.0, 200.0, -10.0),
            (50.0, 20.0),
            Some((0.25, 0.8)),
        ),
        (raw(0.0, 10.0, NAN, 8.0), (0.0, 14.0), None),
        (raw(0.0, 10.0, INF, 8.0), (50.0, 14.0), None),
        (raw(0.0, 10.0, -50.0, 8.0), (0.0, 14.0), None),
    ];
    for (track, (x, y), want) in cases {
        let mut s = GlassRangeSlider::new(track, 0.2, 0.8, 0.1);
        let got = s.on_pointer(PointerEvent::Down { x, y });
        assert_eq!(got, want, "{track:?}");
        assert_eq!(s.range(), want.unwrap_or((0.2, 0.8)), "{track:?}");
    }
}

#[test]
fn long_event_runs_on_extreme_tracks_keep_range_and_lenses_sound() {
    let fields = [
        NAN,
        INF,
        -INF,
        0.0,
        -0.0,
        1e-45,
        f32::MIN_POSITIVE,
        1e-7,
        -1.0,
        -200.0,
        37.5,
        1e20,
        f32::MAX,
        f32::MIN,
    ];
    let keys = [
        KeyCode::Left,
        KeyCode::Right,
        KeyCode::PageUp,
        KeyCode::PageDown,
        KeyCode::Home,
        KeyCode::End,
        KeyCode::Enter,
        KeyCode::Space,
    ];
    let mut seed = 0x9e37_79b9_u32;
    let mut next = move |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed as usize % n
    };
    let mut runs = 0;
    for _ in 0..20_000 {
        let [x, y, w, h] = [(); 4].map(|()| fields[next(fields.len())]);
        let gap = fields[next(fields.len())];
        let mut s = GlassRangeSlider::new(raw(x, y, w, h), 0.2, 0.8, gap);
        for _ in 0..40 {
            let (px, py) = (fields[next(fields.len())], fields[next(fields.len())]);
            match next(5) {
                0 => drop(s.on_pointer(PointerEvent::Down { x: px, y: py })),
                1 => drop(s.on_pointer(PointerEvent::Move { x: px, y: py })),
                2 => drop(s.on_pointer(PointerEvent::Up { x: px, y: py })),
                3 => drop(s.on_key(keys[next(keys.len())])),
                _ => drop(s.step(0.016)),
            }
            let case = format!("track {x:e} {y:e} {w:e} {h:e} gap {gap:e} at {px:e} {py:e}");
            check(&s, &case);
            // Huge finite tracks may overflow a lens; broken fields may not.
            if [x, y, w, h]
                .iter()
                .all(|v| !v.is_finite() || v.abs() < 1e30)
            {
                for l in s.thumb_lenses() {
                    assert!(l.x.is_finite() && l.y.is_finite(), "{case}: {l:?}");
                }
            }
        }
        runs += 1;
    }
    assert_eq!(runs, 20_000);
}

#[test]
fn a_normal_track_drags_as_before() {
    let mut s = GlassRangeSlider::new(UiRect::new(20.0, 10.0, 200.0, 8.0), 0.2, 0.8, 0.1);
    // Left of the padded track, and below it: no press.
    for (x, y) in [(7.0, 14.0), (60.0, 31.0)] {
        assert_eq!(s.on_pointer(PointerEvent::Down { x, y }), None);
    }
    let down = s.on_pointer(PointerEvent::Down { x: 70.0, y: 14.0 });
    assert_eq!(down, Some((0.25, 0.8)));
    let moved = s.on_pointer(PointerEvent::Move { x: 120.0, y: 90.0 });
    assert_eq!(moved, Some((0.5, 0.8)));
    s.on_pointer(PointerEvent::Up { x: 120.0, y: 90.0 });
    assert_eq!(s.on_pointer(PointerEvent::Move { x: 40.0, y: 14.0 }), None);
    assert_eq!(s.range(), (0.5, 0.8));
}
