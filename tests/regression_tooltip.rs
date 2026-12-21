use vitrum::components::{GlassTooltip, UiRect};

#[test]
fn glass_tooltip_clamps_inside_viewport_on_all_four_edges() {
    let viewport = UiRect::new(0.0, 0.0, 400.0, 300.0);
    let mut tip = GlassTooltip::new();

    // Anchor past the bottom edge: above_y >= viewport.y, but still exceeds viewport bottom.
    let bottom_anchor = UiRect::new(150.0, 340.0, 40.0, 24.0);
    tip.show_for_anchor(bottom_anchor, 120.0, 28.0, viewport, 8.0);
    let b = tip.bounds();
    assert!(
        b.y >= viewport.y && b.y + b.height <= viewport.y + viewport.height,
        "tooltip escaped viewport vertically: bounds={b:?}, viewport={viewport:?}"
    );

    // Anchor past the right edge: must clamp horizontally inside viewport.
    let right_anchor = UiRect::new(390.0, 150.0, 40.0, 24.0);
    tip.show_for_anchor(right_anchor, 120.0, 28.0, viewport, 8.0);
    let b = tip.bounds();
    assert!(
        b.x >= viewport.x && b.x + b.width <= viewport.x + viewport.width,
        "tooltip escaped viewport horizontally: bounds={b:?}, viewport={viewport:?}"
    );

    // Anchor near the top edge: flips below and stays inside viewport.
    let top_anchor = UiRect::new(10.0, 4.0, 40.0, 20.0);
    tip.show_for_anchor(top_anchor, 120.0, 28.0, viewport, 8.0);
    let b = tip.bounds();
    assert!(b.y >= top_anchor.y + top_anchor.height);
    assert!(b.y + b.height <= viewport.y + viewport.height);
}
