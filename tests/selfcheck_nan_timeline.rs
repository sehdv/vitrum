//! A timeline never stores a progress from bounds that are not finite.

use vitrum::components::{GlassTimeline, PointerEvent, TimelineEvent, UiRect};

#[test]
fn non_finite_bounds_leave_progress_alone() {
    let good = [40.0_f32, 20.0, 200.0, 12.0];
    for field in 0..4 {
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let mut b = good;
            b[field] = bad;
            // Built directly: `UiRect::new` would sanitize the bad value away.
            let bounds = UiRect {
                x: b[0],
                y: b[1],
                width: b[2],
                height: b[3],
            };
            let mut tl = GlassTimeline::new(bounds, 0.3, vec![0.0, 0.5, 1.0]);
            // Points near the origin too, where a sanitized hit rectangle would land.
            for (x, y) in [(0.0, 0.0), (5.0, 5.0), (140.0, 26.0), (240.0, 26.0)] {
                for event in [
                    PointerEvent::Down { x, y },
                    PointerEvent::Move { x: x + 7.0, y },
                    PointerEvent::Up { x, y },
                ] {
                    let out = tl.on_pointer(event);
                    let case = format!("field {field} = {bad}, {event:?}");
                    assert_eq!(out, None, "{case}");
                    assert_eq!(tl.progress().to_bits(), 0.3_f32.to_bits(), "{case}");
                }
            }
        }
    }
}

#[test]
fn finite_bounds_scrub_as_before() {
    let mut tl = GlassTimeline::new(UiRect::new(40.0, 20.0, 200.0, 12.0), 0.3, vec![0.5]);
    let y = 26.0;
    // (event, expected result, expected progress)
    let steps = [
        (
            PointerEvent::Down { x: 90.0, y },
            Some(TimelineEvent::Scrubbed(0.25)),
            0.25,
        ),
        (
            PointerEvent::Move { x: 190.0, y },
            Some(TimelineEvent::Scrubbed(0.75)),
            0.75,
        ),
        (
            PointerEvent::Move { x: -500.0, y },
            Some(TimelineEvent::Scrubbed(0.0)),
            0.0,
        ),
        (
            PointerEvent::Move { x: 900.0, y },
            Some(TimelineEvent::Scrubbed(1.0)),
            1.0,
        ),
        (PointerEvent::Up { x: 900.0, y }, None, 1.0),
        (PointerEvent::Move { x: 90.0, y }, None, 1.0),
        (
            PointerEvent::Down { x: 142.0, y },
            Some(TimelineEvent::MarkerSelected(0, 0.5)),
            0.5,
        ),
    ];
    for (event, out, progress) in steps {
        assert_eq!(tl.on_pointer(event), out, "{event:?}");
        assert_eq!(tl.progress(), progress, "{event:?}");
    }
}
