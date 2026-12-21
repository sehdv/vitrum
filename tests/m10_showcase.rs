//! Integration tests for Milestone 10: title bar, carousel, timeline, gauge, pill input, and BMP snapshot.

use vitrum::components::{
    GlassCarousel, GlassGauge, GlassPillInput, GlassScene, GlassTimeline, GlassTitleBar,
    PointerEvent, TimelineEvent, TitleBarEvent, UiRect,
};
use vitrum::{encode_bgra_as_bmp, save_bgra_as_bmp};

#[test]
fn m10_widgets_and_scene_compose_and_encode_bmp() {
    let mut title = GlassTitleBar::new(UiRect::new(0.0, 0.0, 800.0, 36.0), 34.0);
    assert_eq!(
        title.on_pointer(PointerEvent::Down { x: 100.0, y: 18.0 }),
        Some(TitleBarEvent::DragStart)
    );

    let mut carousel = GlassCarousel::new(UiRect::new(0.0, 40.0, 400.0, 180.0), 4);
    carousel.next();
    carousel.step(0.15);
    assert_eq!(carousel.state().0, 1);

    let mut timeline = GlassTimeline::new(UiRect::new(20.0, 240.0, 360.0, 12.0), 0.0, vec![0.5]);
    assert_eq!(
        timeline.on_pointer(PointerEvent::Down { x: 200.0, y: 246.0 }),
        Some(TimelineEvent::MarkerSelected(0, 0.5))
    );

    let mut gauge = GlassGauge::new(500.0, 140.0, 44.0, 0.0, 500.0, 100.0);
    gauge.set_value(400.0);
    gauge.step(0.2);

    let mut input = GlassPillInput::new(UiRect::new(20.0, 280.0, 260.0, 36.0), 16);
    input.set_focused(true);
    assert!(input.push_char('o'));
    assert!(input.push_char('k'));
    assert_eq!(input.text(), "ok");

    let mut scene = GlassScene::new();
    assert!(scene.push_lens(carousel.indicator_lens()).is_some());
    assert!(scene.push_lens(timeline.playhead_lens()).is_some());
    assert!(scene.push_lens(gauge.lens()).is_some());
    assert!(scene.push_lens(input.lens()).is_some());

    let bmp = encode_bgra_as_bmp(2, 2, &[255u8; 16]).expect("encode 2x2 bmp");
    assert_eq!(&bmp[0..2], b"BM");

    let tmp_path = std::env::temp_dir().join("vitrum_m10_test_snapshot.bmp");
    save_bgra_as_bmp(&tmp_path, 2, 2, &[200u8; 16]).expect("write bmp");
    assert!(tmp_path.exists());
    let _ = std::fs::remove_file(&tmp_path);
}
