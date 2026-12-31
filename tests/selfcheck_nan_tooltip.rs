//! `GlassTooltip::show_for_anchor` takes rectangles whose fields skipped `UiRect::new`.

use vitrum::components::{GlassTooltip, UiRect};

const WILD: [f32; 5] = [
    f32::NAN,
    f32::INFINITY,
    f32::NEG_INFINITY,
    f32::MAX,
    f32::MIN,
];

fn raw([x, y, width, height]: [f32; 4]) -> UiRect {
    UiRect {
        x,
        y,
        width,
        height,
    }
}

/// Shows the tooltip, lets it fade in and returns its rect and lens as numbers.
fn shown(anchor: UiRect, viewport: UiRect) -> ([f32; 4], Vec<f32>) {
    let mut tip = GlassTooltip::new();
    tip.show_for_anchor(anchor, 120.0, 28.0, viewport, 8.0);
    for _ in 0..30 {
        tip.step(1.0 / 60.0);
    }
    let b = tip.bounds();
    let l = tip.lens_spec().expect("a shown tooltip has a lens");
    let lens = vec![
        l.x,
        l.y,
        l.width,
        l.height,
        l.corner_radius,
        l.opacity,
        l.refraction_boost,
        l.rim_boost,
    ];
    ([b.x, b.y, b.width, b.height], lens)
}

#[test]
fn wild_rect_fields_never_panic_and_read_as_cleaned() {
    let base = [[100.0, 100.0, 40.0, 20.0], [0.0, 0.0, 400.0, 300.0]];
    // One bit per field: the anchor's four, then the viewport's four.
    let masks = (0..8).map(|i| 1u32 << i).chain([0x0f, 0xf0, 0xff]);
    for mask in masks {
        for bad in WILD {
            let mut rects = base;
            for i in (0..8).filter(|i| mask & (1 << i) != 0) {
                rects[i / 4][i % 4] = bad;
            }
            let [a, v] = rects.map(raw);
            let got = shown(a, v);
            let case = format!("mask {mask:#x}, value {bad}");
            assert!(got.0.iter().chain(&got.1).all(|n| n.is_finite()), "{case}");
            let clean = |r: UiRect| UiRect::new(r.x, r.y, r.width, r.height);
            assert_eq!(got, shown(clean(a), clean(v)), "{case}");
        }
    }
}

#[test]
fn ordinary_rects_keep_their_positions() {
    // anchor, tooltip size, viewport, gap, expected position
    type Case = ([f32; 4], [f32; 2], [f32; 4], f32, [f32; 2]);
    const SCREEN: [f32; 4] = [0.0, 0.0, 400.0, 300.0];
    let cases: [Case; 7] = [
        // above, centred
        (
            [100.0, 100.0, 40.0, 20.0],
            [120.0, 28.0],
            SCREEN,
            8.0,
            [60.0, 64.0],
        ),
        // flips below, held at the left edge
        (
            [4.0, 6.0, 32.0, 24.0],
            [120.0, 28.0],
            SCREEN,
            8.0,
            [0.0, 38.0],
        ),
        // held at the right edge
        (
            [380.0, 200.0, 40.0, 24.0],
            [120.0, 28.0],
            SCREEN,
            8.0,
            [280.0, 164.0],
        ),
        // held at the bottom edge
        (
            [100.0, 340.0, 40.0, 20.0],
            [120.0, 28.0],
            SCREEN,
            8.0,
            [60.0, 272.0],
        ),
        // viewport away from the origin
        (
            [60.0, 45.0, 20.0, 10.0],
            [80.0, 20.0],
            [50.0, 40.0, 200.0, 100.0],
            4.0,
            [50.0, 59.0],
        ),
        // tooltip larger than the viewport
        (
            [20.0, 15.0, 10.0, 5.0],
            [100.0, 40.0],
            [10.0, 10.0, 50.0, 20.0],
            8.0,
            [10.0, 10.0],
        ),
        // empty rects
        ([0.0; 4], [80.0, 28.0], [0.0; 4], 8.0, [0.0, 0.0]),
    ];
    for (anchor, [w, h], viewport, gap, [x, y]) in cases {
        let mut tip = GlassTooltip::new();
        tip.show_for_anchor(raw(anchor), w, h, raw(viewport), gap);
        assert_eq!(tip.bounds(), UiRect::new(x, y, w, h), "anchor {anchor:?}");
    }
}
