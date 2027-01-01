//! `GlassColorSwatch::count` gives the number of swatches the control uses.

use vitrum::KeyCode;
use vitrum::components::{GlassColorSwatch, PointerEvent};

/// The count must be where the control's own indices end.
fn check(s: &mut GlassColorSwatch, want: usize, case: &str) {
    assert_eq!(s.count(), want, "{case}");
    assert!(s.swatch_rect(want - 1).is_some(), "{case}");
    assert!(s.swatch_rect(want).is_none(), "{case}");
    assert!(s.swatch_rect(usize::MAX).is_none(), "{case}");
    assert!(s.selected().0 < want, "{case}");
    s.select(usize::MAX);
    assert_eq!(s.selected().0, want - 1, "{case}");
    assert_eq!(s.count(), want, "{case}");
}

#[test]
fn count_is_the_number_of_swatches_in_use() {
    // (colors given, swatches in use); an empty list gets one default color
    for (given, want) in [(0, 1), (1, 1), (2, 2), (5, 5), (1000, 1000)] {
        for v in [8.0, f32::NAN, f32::INFINITY, -1.0] {
            let case = format!("{given} {v}");
            let mut s = GlassColorSwatch::new([v, v], v, v, vec![[v; 3]; given]);
            check(&mut s, want, &case);
            for key in [KeyCode::Home, KeyCode::Left, KeyCode::Right, KeyCode::End] {
                s.on_key(key);
                assert_eq!(s.count(), want, "{case} {key:?}");
            }
            for x in [0.0, 1.0e9, f32::NAN] {
                s.on_pointer(PointerEvent::Down { x, y: x });
                assert_eq!(s.count(), want, "{case} {x}");
            }
            for index in [0, want - 1, want, usize::MAX] {
                s.select(index);
                assert_eq!(s.count(), want, "{case} {index}");
            }
            check(&mut s, want, &case);
        }
    }
}
