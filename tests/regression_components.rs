use vitrum::components::{GlassPopover, PointerEvent};

#[test]
fn glass_popover_sanitizes_non_finite_width_and_row_height_to_usable_minimums() {
    for bad_width in [f32::INFINITY, f32::NEG_INFINITY, f32::NAN, -10.0, 0.0] {
        let mut menu = GlassPopover::new(10.0, 20.0, bad_width, 3, f32::INFINITY);
        let b = menu.bounds();
        assert!(
            b.width.is_finite() && b.width >= 60.0,
            "width={bad_width} produced unusable popover width {}",
            b.width
        );
        assert!(
            b.height.is_finite() && b.height >= 20.0,
            "non-finite row_height produced unusable popover height {}",
            b.height
        );

        // Hit-testing the first row must succeed on the sanitized popover.
        menu.on_pointer(PointerEvent::Move {
            x: b.x + 30.0,
            y: b.y + 16.0,
        });
        assert_eq!(menu.hovered(), Some(0));
    }
}
