//! Self-check of `GlassTextArea` with bounds that are no real numbers.

use vitrum::components::{GlassTextArea, PointerEvent, TextLayout, UiRect};
use vitrum::{KeyCode, LensSpec, Modifiers};

const ODD: [f32; 9] = [
    f32::NAN,
    f32::INFINITY,
    f32::NEG_INFINITY,
    -5.0,
    -0.0,
    0.0,
    f32::MIN_POSITIVE,
    f32::MAX,
    -f32::MAX,
];
const GOOD: [f32; 4] = [100.0, 50.0, 200.0, 80.0];

/// One char per 20 px line, ten lines.
struct Lines;

impl TextLayout for Lines {
    fn caret(&self, offset: usize) -> UiRect {
        UiRect::new(0.0, offset.min(9) as f32 * 20.0, 1.0, 20.0)
    }

    fn offset_at(&self, [_, y]: [f32; 2]) -> usize {
        (y / 20.0).clamp(0.0, 9.0) as usize
    }

    fn height(&self) -> f32 {
        200.0
    }
}

fn raw([x, y, width, height]: [f32; 4]) -> UiRect {
    UiRect {
        x,
        y,
        width,
        height,
    }
}

/// Every mix of the odd and one good value over the four fields, and good edge cases.
fn cases() -> Vec<[f32; 4]> {
    let mut cases = vec![
        [-30.0, -40.0, 200.0, 80.0],
        [1.0, 2.0, 0.0, 0.0],
        [1.0, 2.0, 5.0, 300.0],
    ];
    let [xs, ys, widths, heights] = GOOD.map(|good| {
        let mut values = ODD.to_vec();
        values.push(good);
        values
    });
    for &x in &xs {
        for &y in &ys {
            for &width in &widths {
                for &height in &heights {
                    cases.push([x, y, width, height]);
                }
            }
        }
    }
    assert_eq!(cases.len(), 10_003);
    cases
}

/// What the bounds should be taken as.
fn repaired([x, y, width, height]: [f32; 4]) -> [f32; 4] {
    let real = |v: f32| if v.is_finite() { v } else { 0.0 };
    [
        real(x),
        real(y),
        real(width).max(0.0),
        real(height).max(0.0),
    ]
}

fn area(bounds: [f32; 4]) -> GlassTextArea {
    let mut a = GlassTextArea::new(raw(bounds), 100);
    a.edit_mut().set_text("abcdefghij");
    a
}

fn check(lenses: &[LensSpec], case: [f32; 4]) {
    for l in lenses {
        let all = [l.x, l.y, l.width, l.height, l.corner_radius, l.opacity];
        assert!(all.iter().all(|v| v.is_finite()), "{case:?}: {l:?}");
        assert!(
            l.width >= 0.0 && l.height >= 0.0 && l.corner_radius >= 0.0,
            "{case:?}: {l:?}"
        );
    }
}

#[test]
fn only_the_odd_field_is_repaired() {
    for case in cases() {
        let [x, y, width, height] = repaired(case);
        let lenses = area(case).lenses();
        check(&lenses, case);
        let l = &lenses[0];
        assert_eq!(
            [l.x, l.y, l.width, l.height, l.corner_radius],
            [
                x,
                y,
                width.max(1.0),
                height.max(1.0),
                12.0_f32.min(0.5 * width.min(height)),
            ],
            "{case:?}"
        );
    }
}

#[test]
fn input_on_odd_bounds_keeps_the_lenses_valid() {
    use KeyCode::{Down, End, Home, PageDown, PageUp, Up};
    for case in cases() {
        let mut a = area(case);
        let mut same = area(repaired(case));
        for a in [&mut a, &mut same] {
            a.set_focused(true);
            a.text_changed(&Lines);
        }
        let [x, y, width, height] = repaired(case);
        let (right, top) = (x + width - 4.0, y + 4.0);
        let events = [
            PointerEvent::Down {
                x: x + 10.0,
                y: top,
            },
            PointerEvent::Move {
                x: x + 10.0,
                y: top + 30.0,
            },
            PointerEvent::Up {
                x: x + 10.0,
                y: top + 30.0,
            },
            PointerEvent::Move { x: right, y: top },
            PointerEvent::Down { x: right, y: top },
            PointerEvent::Move {
                x: right,
                y: top + 30.0,
            },
            PointerEvent::Up {
                x: right,
                y: top + 30.0,
            },
            PointerEvent::Leave,
        ];
        for event in events {
            a.on_pointer(event, false, &Lines);
            same.on_pointer(event, false, &Lines);
            check(&a.lenses(), case);
            // The good area does reach its scroll bar, so the bar's lens is checked too.
            if case == GOOD && event == (PointerEvent::Down { x: right, y: top }) {
                assert_eq!(a.lenses().len(), 2);
            }
        }
        for key in [Up, Down, PageDown, PageUp, Home, End] {
            a.on_key(Modifiers::NONE, key, &Lines);
            same.on_key(Modifiers::NONE, key, &Lines);
            check(&a.lenses(), case);
        }
        assert_eq!(
            a.on_wheel([0.0, 50.0]),
            same.on_wheel([0.0, 50.0]),
            "{case:?}"
        );
        a.step(0.02);
        same.step(0.02);
        check(&a.lenses(), case);
        assert_eq!(a.lenses().len(), same.lenses().len(), "{case:?}");
        assert_eq!(a.offset(), same.offset(), "{case:?}");
        assert_eq!(a.edit().caret(), same.edit().caret(), "{case:?}");
    }
}
