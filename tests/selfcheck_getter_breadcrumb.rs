//! The breadcrumb tells how many crumbs it has.

use vitrum::KeyCode;
use vitrum::components::{GlassBreadcrumb, PointerEvent};

/// The count must be the range the control itself moves in and clicks.
fn check(bc: &mut GlassBreadcrumb, expected: usize, case: &str) {
    assert_eq!(bc.count(), expected, "{case}");
    assert_eq!(bc.on_key(KeyCode::End), None, "{case}");
    assert_eq!(bc.on_key(KeyCode::Enter), expected.checked_sub(1), "{case}");
    for _ in 0..expected.saturating_add(2) {
        bc.on_key(KeyCode::Right);
    }
    assert_eq!(bc.on_key(KeyCode::Space), expected.checked_sub(1), "{case}");
}

#[test]
fn count_is_the_number_of_widths_through_every_input() {
    let many = vec![40.0; 300];
    let table: [(&str, &[f32]); 6] = [
        ("empty", &[]),
        ("one", &[50.0]),
        ("three", &[50.0, 70.0, 60.0]),
        ("zero and negative widths", &[0.0, -5.0]),
        (
            "non-finite widths",
            &[f32::NAN, f32::INFINITY, f32::NEG_INFINITY],
        ),
        ("many", &many),
    ];
    for (case, widths) in table {
        for (x, gap) in [(0.0, 8.0), (f32::NAN, -1.0), (f32::MAX, f32::INFINITY)] {
            let n = widths.len();
            let mut bc = GlassBreadcrumb::new(x, 0.0, 28.0, gap, widths);
            check(&mut bc, n, case);
            for event in [
                PointerEvent::Move { x: 5.0, y: 5.0 },
                PointerEvent::Down { x: 5.0, y: 5.0 },
                PointerEvent::Up { x: 5.0, y: 5.0 },
                PointerEvent::Down {
                    x: f32::MAX,
                    y: f32::NAN,
                },
                PointerEvent::Leave,
            ] {
                bc.on_pointer(event);
                assert_eq!(bc.count(), n, "{case}: {event:?}");
            }
            for key in [
                KeyCode::Left,
                KeyCode::Home,
                KeyCode::Right,
                KeyCode::Escape,
            ] {
                bc.on_key(key);
                assert_eq!(bc.count(), n, "{case}: {key:?}");
            }
            for dt in [0.0, 1.0 / 60.0, -1.0, f32::NAN, f32::MAX] {
                bc.step(dt);
                assert_eq!(bc.count(), n, "{case}: step {dt}");
            }
            check(&mut bc, n, case);
        }
    }
}
