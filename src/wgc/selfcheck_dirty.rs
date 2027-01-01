//! Attack tests for the joining of changed areas across drained frames.

use super::*;
use crate::dirty::{dirty_regions_intersect_window, union_window_dirty_rect};

const BASE: (u32, u32) = (1920, 1080);
/// Same pixel count, same width or same height as `BASE` must still count as another size.
const SIZES: [(u32, u32); 5] = [BASE, (1080, 1920), (1921, 1080), (1920, 1079), (0, 0)];

fn region(x: u32, y: u32, width: u32, height: u32) -> TextureRegion {
    TextureRegion {
        x,
        y,
        width,
        height,
    }
}

fn lists() -> Vec<Option<Vec<TextureRegion>>> {
    let near = region(0, 0, 10, 10);
    let far = region(900, 600, 10, 10);
    let edge = region(130, 40, 5, 5);
    let huge = region(u32::MAX - 1, 0, u32::MAX, u32::MAX);
    vec![
        None,
        Some(vec![]),
        Some(vec![near]),
        Some(vec![far]),
        Some(vec![far, near]),
        Some(vec![near, near]),
        Some(vec![edge, huge]),
    ]
}

/// Every sequence of 1 to `len` items.
fn sequences<T: Clone>(items: &[T], len: usize) -> Vec<Vec<T>> {
    let mut all = Vec::new();
    let mut last = vec![Vec::new()];
    for _ in 0..len {
        last = last
            .iter()
            .flat_map(|head: &Vec<T>| {
                items.iter().map(move |item| {
                    let mut next = head.clone();
                    next.push(item.clone());
                    next
                })
            })
            .collect();
        all.extend(last.iter().cloned());
    }
    all
}

fn join_all(frames: &[FrameAreas]) -> FrameAreas {
    frames
        .iter()
        .cloned()
        .reduce(join_frame_areas)
        .expect("at least one frame")
}

#[test]
fn every_short_drain_matches_the_rule() {
    let frames: Vec<FrameAreas> = SIZES
        .iter()
        .flat_map(|&size| lists().into_iter().map(move |list| (size, list)))
        .collect();
    let drains = sequences(&frames, 3);
    assert_eq!(drains.len(), 35 + 35 * 35 + 35 * 35 * 35);
    for drain in &drains {
        let size = drain[drain.len() - 1].0;
        let same_size = drain.iter().all(|f| f.0 == size);
        let all_listed = drain.iter().all(|f| f.1.is_some());
        let expected = (same_size && all_listed).then(|| {
            drain
                .iter()
                .flat_map(|f| f.1.clone().expect("listed"))
                .collect()
        });
        // A single frame is passed through as it is.
        assert_eq!(join_all(drain), (size, expected), "{drain:?}");
    }
}

#[test]
fn long_drain_keeps_the_first_area_and_the_order() {
    let drain: Vec<FrameAreas> = (0..500)
        .map(|x| (BASE, Some(vec![region(x, 0, 1, 1)])))
        .collect();
    let expected = (0..500).map(|x| region(x, 0, 1, 1)).collect();
    assert_eq!(join_all(&drain), (BASE, Some(expected)));
}

#[test]
fn joined_areas_redraw_whatever_any_frame_would_have() {
    let monitor = ScreenRect::from_xywh(-1920, -100, 1920, 1080);
    let windows = [
        ScreenRect::from_xywh(-1920, -100, 100, 100),
        ScreenRect::from_xywh(-1100, 450, 200, 200),
        ScreenRect::from_xywh(-50, -150, 300, 300),
        ScreenRect::from_xywh(4000, 4000, 100, 100),
    ];
    let frames: Vec<FrameAreas> = lists().into_iter().map(|list| (BASE, list)).collect();
    let drains = sequences(&frames, 3);
    assert_eq!(drains.len(), 7 + 7 * 7 + 7 * 7 * 7);
    for drain in &drains {
        let joined = join_all(drain).1;
        for window in windows {
            for halo in [0, 32] {
                let hits = |list: &Option<Vec<TextureRegion>>| {
                    dirty_regions_intersect_window(list.as_deref(), window, monitor, BASE, halo)
                };
                let case = format!("{drain:?} {window:?} {halo}");
                assert_eq!(hits(&joined), drain.iter().any(|f| hits(&f.1)), "{case}");

                // The rectangle presented to the screen covers every frame's change.
                let rect = |list: &Option<Vec<TextureRegion>>| {
                    union_window_dirty_rect(list.as_deref(), window, monitor, BASE, halo)
                };
                let expected = joined.as_ref().and_then(|_| {
                    drain
                        .iter()
                        .filter_map(|f| rect(&f.1))
                        .reduce(|a, b| ScreenRect {
                            left: a.left.min(b.left),
                            top: a.top.min(b.top),
                            right: a.right.max(b.right),
                            bottom: a.bottom.max(b.bottom),
                        })
                });
                assert_eq!(rect(&joined), expected, "{case}");
            }
        }
    }
}
