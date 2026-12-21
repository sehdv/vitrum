//! WGC dirty-region intersection culling and swap-chain dirty-rect mapping.

use crate::types::{ScreenRect, TextureRegion, crop_screen_rect_to_texture};

/// Extra margin (in physical pixels) around a window when testing WGC dirty regions so
/// wide Dual-Kawase blur halos near the window boundary still trigger a refresh.
pub const DEFAULT_BLUR_HALO_PX: u32 = 32;

fn regions_overlap(a: TextureRegion, b: TextureRegion) -> bool {
    let a_right = a.x.saturating_add(a.width);
    let a_bottom = a.y.saturating_add(a.height);
    let b_right = b.x.saturating_add(b.width);
    let b_bottom = b.y.saturating_add(b.height);
    a.x < b_right && a_right > b.x && a.y < b_bottom && a_bottom > b.y
}

fn expand_region(region: TextureRegion, halo_px: u32, frame_w: u32, frame_h: u32) -> TextureRegion {
    let x0 = region.x.saturating_sub(halo_px);
    let y0 = region.y.saturating_sub(halo_px);
    let x1 = region
        .x
        .saturating_add(region.width)
        .saturating_add(halo_px)
        .min(frame_w);
    let y1 = region
        .y
        .saturating_add(region.height)
        .saturating_add(halo_px)
        .min(frame_h);
    TextureRegion {
        x: x0,
        y: y0,
        width: x1.saturating_sub(x0),
        height: y1.saturating_sub(y0),
    }
}

/// Returns `true` when any reported WGC dirty region intersects `win_rect` expanded by `halo_px`.
///
/// When `dirty` is `None` (full-frame capture or OS without `DirtyRegions()`), returns `true`
/// conservatively so rendering never stalls. An empty slice `&[]` means zero desktop pixels
/// changed and returns `false`.
#[must_use]
pub fn dirty_regions_intersect_window(
    dirty: Option<&[TextureRegion]>,
    win_rect: ScreenRect,
    monitor_rect: ScreenRect,
    frame_size: (u32, u32),
    halo_px: u32,
) -> bool {
    let Some(regions) = dirty else {
        return true;
    };
    if regions.is_empty() {
        return false;
    }
    let Some(win_tex) =
        crop_screen_rect_to_texture(win_rect, monitor_rect, frame_size.0, frame_size.1)
    else {
        return true;
    };
    let expanded = expand_region(win_tex, halo_px, frame_size.0, frame_size.1);
    regions
        .iter()
        .copied()
        .any(|r| regions_overlap(r, expanded))
}

/// Computes the union of `dirty` regions intersected with `win_rect` (+ `halo_px`), converted
/// into window-local `[0..win_w, 0..win_h]` swap-chain coordinates for `Present1`.
///
/// Returns `None` when `dirty` is `None` (caller should present the full swap chain) or when no
/// dirty region intersects the window.
#[must_use]
pub fn union_window_dirty_rect(
    dirty: Option<&[TextureRegion]>,
    win_rect: ScreenRect,
    monitor_rect: ScreenRect,
    frame_size: (u32, u32),
    halo_px: u32,
) -> Option<ScreenRect> {
    let regions = dirty?;
    if regions.is_empty() {
        return None;
    }
    let win_tex = crop_screen_rect_to_texture(win_rect, monitor_rect, frame_size.0, frame_size.1)?;
    let expanded_win = expand_region(win_tex, halo_px, frame_size.0, frame_size.1);

    let mut min_x = u32::MAX;
    let mut min_y = u32::MAX;
    let mut max_x = 0u32;
    let mut max_y = 0u32;
    let mut any = false;

    for r in regions.iter().copied() {
        if !regions_overlap(r, expanded_win) {
            continue;
        }
        let exp_r = expand_region(r, halo_px, frame_size.0, frame_size.1);
        let ix0 = exp_r.x.max(win_tex.x);
        let iy0 = exp_r.y.max(win_tex.y);
        let ix1 = exp_r
            .x
            .saturating_add(exp_r.width)
            .min(win_tex.x.saturating_add(win_tex.width));
        let iy1 = exp_r
            .y
            .saturating_add(exp_r.height)
            .min(win_tex.y.saturating_add(win_tex.height));
        if ix1 > ix0 && iy1 > iy0 {
            min_x = min_x.min(ix0);
            min_y = min_y.min(iy0);
            max_x = max_x.max(ix1);
            max_y = max_y.max(iy1);
            any = true;
        }
    }

    if !any {
        return None;
    }

    let win_origin_in_frame_x = (win_rect.left - monitor_rect.left) as i64;
    let win_origin_in_frame_y = (win_rect.top - monitor_rect.top) as i64;
    let left = (min_x as i64 - win_origin_in_frame_x).max(0) as i32;
    let top = (min_y as i64 - win_origin_in_frame_y).max(0) as i32;
    let right = (max_x as i64 - win_origin_in_frame_x).clamp(0, win_rect.width() as i64) as i32;
    let bottom = (max_y as i64 - win_origin_in_frame_y).clamp(0, win_rect.height() as i64) as i32;
    (right > left && bottom > top).then_some(ScreenRect {
        left,
        top,
        right,
        bottom,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(left: i32, top: i32, right: i32, bottom: i32) -> ScreenRect {
        ScreenRect {
            left,
            top,
            right,
            bottom,
        }
    }

    #[test]
    fn disjoint_and_empty_dirty_regions_skip_gpu_work() {
        let monitor = rect(0, 0, 1920, 1080);
        let win = rect(100, 100, 600, 500);
        let far_dirty = [TextureRegion {
            x: 1200,
            y: 700,
            width: 80,
            height: 80,
        }];
        assert!(!dirty_regions_intersect_window(
            Some(&far_dirty),
            win,
            monitor,
            (1920, 1080),
            DEFAULT_BLUR_HALO_PX,
        ));
        assert!(!dirty_regions_intersect_window(
            Some(&[]),
            win,
            monitor,
            (1920, 1080),
            DEFAULT_BLUR_HALO_PX,
        ));
        assert!(dirty_regions_intersect_window(
            None,
            win,
            monitor,
            (1920, 1080),
            DEFAULT_BLUR_HALO_PX,
        ));
    }

    #[test]
    fn halo_adjacent_dirty_rect_triggers_refresh_and_maps_to_window_space() {
        let monitor = rect(-1920, 0, 0, 1080);
        let win = rect(-1720, 200, -1120, 700); // frame x=200..800, y=200..700
        let adjacent = [TextureRegion {
            x: 185,
            y: 250,
            width: 10,
            height: 40,
        }];
        assert!(dirty_regions_intersect_window(
            Some(&adjacent),
            win,
            monitor,
            (1920, 1080),
            DEFAULT_BLUR_HALO_PX,
        ));
        let mapped = union_window_dirty_rect(
            Some(&adjacent),
            win,
            monitor,
            (1920, 1080),
            DEFAULT_BLUR_HALO_PX,
        )
        .expect("halo overlaps window");
        assert_eq!(mapped.left, 0);
        assert!(mapped.right > 0 && mapped.bottom > mapped.top);
    }
}
