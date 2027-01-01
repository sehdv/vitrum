//! `show_above` takes rectangles whose public fields skipped `UiRect::new`.

use vitrum::LensSpec;
use vitrum::components::{GlassContextBar, UiRect};

fn shown(selection: UiRect, viewport: UiRect) -> LensSpec {
    let mut bar = GlassContextBar::new(3);
    bar.show_above(selection, 200.0, 36.0, viewport);
    bar.step(0.1);
    bar.bar_lens().expect("shown bar has a lens")
}

#[test]
fn hostile_rectangle_fields_never_panic_and_stay_finite() {
    let bad = [
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
        f32::MAX,
        f32::MIN,
    ];
    let sel = [200.0, 180.0, 100.0, 24.0];
    let vp = [0.0, 0.0, 600.0, 400.0];
    let rect = |[x, y, width, height]: [f32; 4]| UiRect {
        x,
        y,
        width,
        height,
    };
    for value in bad {
        // One field at a time, then every field of one or both rectangles at once.
        let mut cases = vec![
            ([value; 4], vp),
            (sel, [value; 4]),
            ([value; 4], [value; 4]),
        ];
        for field in 0..4 {
            let (mut s, mut v) = (sel, vp);
            s[field] = value;
            v[field] = value;
            cases.extend([(s, vp), (sel, v), (s, v)]);
        }
        for (s, v) in cases {
            let lens = shown(rect(s), rect(v));
            let out = [lens.x, lens.y, lens.width, lens.height, lens.corner_radius];
            assert!(out.iter().all(|n| n.is_finite()), "{s:?} {v:?} -> {out:?}");
        }
    }
}

#[test]
fn ordinary_rectangles_keep_their_positions() {
    // (selection, viewport, expected bar origin) for a 200 x 36 bar.
    let cases = [
        (
            [200.0, 180.0, 100.0, 24.0],
            [0.0, 0.0, 600.0, 400.0],
            [150.0, 134.0],
        ),
        (
            [200.0, 20.0, 100.0, 24.0],
            [0.0, 0.0, 600.0, 400.0],
            [150.0, 54.0],
        ),
        (
            [0.0, 180.0, 20.0, 24.0],
            [0.0, 0.0, 600.0, 400.0],
            [0.0, 134.0],
        ),
        (
            [590.0, 180.0, 10.0, 24.0],
            [0.0, 0.0, 600.0, 400.0],
            [400.0, 134.0],
        ),
        (
            [0.0, 0.0, 10.0, 10.0],
            [100.0, 50.0, 300.0, 200.0],
            [100.0, 50.0],
        ),
        (
            [50.0, 50.0, 10.0, 10.0],
            [10.0, 10.0, 100.0, 20.0],
            [10.0, 10.0],
        ),
        (
            [-300.0, -100.0, 40.0, 20.0],
            [-500.0, -400.0, 600.0, 500.0],
            [-380.0, -146.0],
        ),
    ];
    for ([x, y, w, h], [vx, vy, vw, vh], expected) in cases {
        let lens = shown(UiRect::new(x, y, w, h), UiRect::new(vx, vy, vw, vh));
        assert_eq!(
            [lens.x, lens.y],
            expected,
            "selection {x},{y} viewport {vx},{vy}"
        );
        assert_eq!([lens.width, lens.height], [200.0, 36.0]);
    }
}
