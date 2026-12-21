use vitrum::ScreenRect;

#[test]
fn screen_rect_width_and_height_preserve_full_u32_span_across_zero() {
    let wide = ScreenRect {
        left: -1_500_000_000,
        top: -1_500_000_000,
        right: 1_500_000_000,
        bottom: 1_500_000_000,
    };
    assert_eq!(wide.width(), 3_000_000_000);
    assert_eq!(wide.height(), 3_000_000_000);

    let full = ScreenRect {
        left: i32::MIN,
        top: i32::MIN,
        right: i32::MAX,
        bottom: i32::MAX,
    };
    assert_eq!(full.width(), u32::MAX);
    assert_eq!(full.height(), u32::MAX);

    let inverted = ScreenRect {
        left: 100,
        top: 200,
        right: -50,
        bottom: 100,
    };
    assert_eq!(inverted.width(), 0);
    assert_eq!(inverted.height(), 0);

    let normal = ScreenRect::from_xywh(-1920, -1080, 1920, 1080);
    assert_eq!(normal.width(), 1920);
    assert_eq!(normal.height(), 1080);
}

#[test]
fn screen_rect_zero_span_returns_zero() {
    let empty = ScreenRect::from_xywh(42, -17, 0, 0);
    assert_eq!(empty.width(), 0);
    assert_eq!(empty.height(), 0);
}
