//! `GlassMiniPlayer` never keeps a progress that is not finite.

use vitrum::components::{GlassMiniPlayer, UiRect};

/// Progress passed in and the progress that must be stored.
const CASES: [(f32, f32); 8] = [
    (f32::NAN, 0.0),
    (f32::INFINITY, 0.0),
    (f32::NEG_INFINITY, 0.0),
    (-1.0, 0.0),
    (0.0, 0.0),
    (0.5, 0.5),
    (1.0, 1.0),
    (2.0, 1.0),
];

#[test]
fn new_stores_a_finite_progress_in_range() {
    for (input, expected) in CASES {
        let mut player = GlassMiniPlayer::new(UiRect::new(0.0, 0.0, 220.0, 44.0), false, input);
        assert_eq!(player.progress(), expected, "progress {input}");
        player.toggle_play();
        assert_eq!(player.progress(), expected, "progress {input} after toggle");
        let lens = player.lens_spec();
        for v in [lens.x, lens.y, lens.width, lens.height, lens.corner_radius] {
            assert!(v.is_finite(), "lens for progress {input}");
        }
    }
}
