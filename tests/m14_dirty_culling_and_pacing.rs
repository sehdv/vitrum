use std::time::Duration;

use vitrum::{
    DEFAULT_BLUR_HALO_PX, ScreenRect, TextureRegion, clamp_min_update_interval,
    dirty_regions_intersect_window, union_window_dirty_rect,
};

fn srect(left: i32, top: i32, right: i32, bottom: i32) -> ScreenRect {
    ScreenRect {
        left,
        top,
        right,
        bottom,
    }
}

#[test]
fn m14_dirty_region_culling_handles_disjoint_overlap_halo_and_fallback() {
    let monitor = srect(0, 0, 2560, 1440);
    let win = srect(400, 300, 1200, 900);
    let frame_size = (2560, 1440);

    // 1. Far away update outside window + 32px blur halo -> skip GPU pass.
    let far = [TextureRegion {
        x: 2000,
        y: 1200,
        width: 120,
        height: 80,
    }];
    assert!(!dirty_regions_intersect_window(
        Some(&far),
        win,
        monitor,
        frame_size,
        DEFAULT_BLUR_HALO_PX,
    ));
    assert!(
        union_window_dirty_rect(Some(&far), win, monitor, frame_size, DEFAULT_BLUR_HALO_PX)
            .is_none()
    );

    // 2. Just inside the 32px blur halo next to the window left edge -> render & clamp to window edge.
    let halo = [TextureRegion {
        x: 380,
        y: 350,
        width: 12,
        height: 60,
    }];
    assert!(dirty_regions_intersect_window(
        Some(&halo),
        win,
        monitor,
        frame_size,
        DEFAULT_BLUR_HALO_PX,
    ));
    let dirty_win =
        union_window_dirty_rect(Some(&halo), win, monitor, frame_size, DEFAULT_BLUR_HALO_PX)
            .expect("halo rect maps to swapchain coordinates");
    assert_eq!(dirty_win.left, 0);
    assert!(dirty_win.right > 0);
    assert!(dirty_win.top >= 18);

    // 3. `None` (full frame or older OS without DirtyRegions) -> conservatively render.
    assert!(dirty_regions_intersect_window(
        None,
        win,
        monitor,
        frame_size,
        DEFAULT_BLUR_HALO_PX,
    ));
    // 4. Empty slice -> skip.
    assert!(!dirty_regions_intersect_window(
        Some(&[]),
        win,
        monitor,
        frame_size,
        DEFAULT_BLUR_HALO_PX,
    ));
}

#[test]
fn m14_win11_24h2_min_update_interval_clamps_zero_and_preserves_higher() {
    assert_eq!(
        clamp_min_update_interval(Duration::ZERO),
        Duration::from_millis(1)
    );
    assert_eq!(
        clamp_min_update_interval(Duration::from_micros(500)),
        Duration::from_millis(1)
    );
    assert_eq!(
        clamp_min_update_interval(Duration::from_millis(8)),
        Duration::from_millis(8)
    );
}
