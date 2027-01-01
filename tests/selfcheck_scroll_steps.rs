//! A wheel or key step counts from where the glide is going, not from what is shown.

use vitrum::components::{GlassScrollArea, PointerEvent, UiRect};
use vitrum::{KeyCode, Scroller};

const VIEW: f32 = 200.0;
const CONTENT: f32 = 1000.0;
const MAX: f32 = CONTENT - VIEW;

fn area(content: [f32; 2]) -> GlassScrollArea {
    GlassScrollArea::new(UiRect::new(0.0, 0.0, VIEW, VIEW), content)
}

fn settle(a: &mut GlassScrollArea) {
    for _ in 0..400 {
        a.step(0.02);
    }
}

fn near(a: [f32; 2], b: [f32; 2]) {
    assert!(
        (a[0] - b[0]).abs() < 0.1 && (a[1] - b[1]).abs() < 0.1,
        "{a:?} != {b:?}"
    );
}

/// A resting area at `start` on both axes.
fn at(start: f32) -> GlassScrollArea {
    let mut a = area([CONTENT; 2]);
    a.scroll_to([start; 2]);
    settle(&mut a);
    near(a.offset(), [start; 2]);
    a
}

#[test]
fn steps_add_up_on_both_axes_with_or_without_frames_between() {
    let deltas = [-2000.0, -130.0, -40.0, 40.0, 130.0, 2000.0];
    for start in [0.0, 300.0, MAX] {
        for a in deltas {
            for b in deltas {
                for c in deltas {
                    for frames in [0, 1, 4] {
                        let mut s = at(start);
                        let mut want = [start; 2];
                        for d in [a, b, c] {
                            // The axes go opposite ways.
                            let delta = [d, -d];
                            let room = want
                                .iter()
                                .zip(delta)
                                .any(|(&w, d)| if d > 0.0 { w < MAX } else { w > 0.0 });
                            assert_eq!(s.on_wheel(delta), room, "{start} {a} {b} {c} {frames}");
                            for (w, d) in want.iter_mut().zip(delta) {
                                *w = (*w + d).clamp(0.0, MAX);
                            }
                            for _ in 0..frames {
                                s.step(0.016);
                            }
                        }
                        settle(&mut s);
                        near(s.offset(), want);
                    }
                }
            }
        }
    }
}

#[test]
fn a_key_straight_back_is_taken() {
    use KeyCode::{Down, End, Home, Left, PageDown, PageUp, Right, Up};
    let page = VIEW - 40.0;
    // From rest at the given offset on both axes.
    let cases = [
        (0.0, End, Home, [0.0, 0.0]),
        (MAX, Home, End, [MAX, MAX]),
        (0.0, Right, Left, [0.0, 0.0]),
        (0.0, Down, Up, [0.0, 0.0]),
        (0.0, PageDown, PageUp, [0.0, 0.0]),
        (MAX, Left, Right, [MAX, MAX]),
        (MAX, PageUp, PageDown, [MAX, MAX]),
        (0.0, End, PageUp, [0.0, MAX - page]),
        (MAX, Home, Down, [MAX, 40.0]),
    ];
    for (start, first, back, want) in cases {
        for frames in [0, 1, 5] {
            let mut a = at(start);
            assert!(a.on_key(first), "{first:?}");
            for _ in 0..frames {
                a.step(0.016);
            }
            assert!(a.on_key(back), "{first:?} {back:?} after {frames}");
            settle(&mut a);
            near(a.offset(), want);
        }
    }
}

#[test]
fn a_step_past_the_target_is_refused_and_leaves_the_glide_alone() {
    let cases = [
        (0.0, [MAX, MAX], [40.0, 0.0]),
        (0.0, [MAX, MAX], [0.0, 2000.0]),
        (0.0, [2000.0, 2000.0], [1.0, 1.0]),
        (MAX, [-MAX, -MAX], [-40.0, -40.0]),
    ];
    for (start, go, more) in cases {
        for frames in [0, 1, 5, 20] {
            let mut a = at(start);
            assert!(a.on_wheel(go));
            for _ in 0..frames {
                a.step(0.016);
            }
            let mut alone = a.clone();
            assert!(!a.on_wheel(more), "{go:?} {more:?} after {frames}");
            for bad in [[0.0, 0.0], [f32::NAN, f32::INFINITY]] {
                assert!(!a.on_wheel(bad));
            }
            for _ in 0..100 {
                a.step(0.016);
                alone.step(0.016);
                assert_eq!(a.offset(), alone.offset());
            }
        }
    }
}

/// Momentum after a flick, and the bounce back from past a limit.
#[test]
fn a_step_into_a_flick_or_a_bounce_counts_like_a_scroller() {
    use PointerEvent::{Down, Move, Up};
    for (start, travel) in [(300.0, 20.0), (300.0, -20.0), (0.0, 30.0), (MAX, -30.0)] {
        for frames in [0, 3, 30] {
            for delta in [-130.0, -40.0, 40.0, 130.0] {
                let mut a = area([VIEW, CONTENT]);
                let mut s = Scroller::new(CONTENT, VIEW);
                a.scroll_to([0.0, start]);
                s.scroll_to(start);
                for _ in 0..400 {
                    a.step(0.02);
                    s.step(0.02);
                }
                a.on_pointer(Down { x: 50.0, y: 100.0 });
                s.begin_drag(100.0);
                for i in 1..=5 {
                    let y = 100.0 + travel * i as f32;
                    a.on_pointer(Move { x: 50.0, y });
                    s.drag_to(y);
                    a.step(0.01);
                    s.step(0.01);
                }
                // Refused while dragging.
                assert!(!a.on_wheel([0.0, delta]));
                a.on_pointer(Up { x: 50.0, y: 0.0 });
                s.end_drag();
                for _ in 0..frames {
                    a.step(0.016);
                    s.step(0.016);
                }
                if a.on_wheel([0.0, delta]) {
                    s.wheel(delta);
                }
                for _ in 0..600 {
                    a.step(0.016);
                    s.step(0.016);
                    assert_eq!(
                        a.offset()[1],
                        s.offset(),
                        "{start} {travel} {frames} {delta}"
                    );
                }
                assert!((0.0..=MAX).contains(&a.offset()[1]));
            }
        }
    }
}

#[test]
fn a_shrink_mid_glide_moves_the_target_to_the_new_end() {
    for content in [700.0, 250.0, 200.0] {
        for frames in [0, 1, 5, 20] {
            let mut a = at(0.0);
            assert!(a.on_wheel([2000.0, 2000.0]));
            for _ in 0..frames {
                a.step(0.016);
            }
            a.set_content([content; 2]);
            let max = content - VIEW;
            assert!(!a.on_wheel([40.0, 40.0]));
            assert_eq!(a.on_wheel([-40.0, -40.0]), max > 0.0);
            settle(&mut a);
            near(a.offset(), [(max - 40.0).max(0.0); 2]);
        }
    }
}

/// Where every glide ends: a copy left alone until it rests.
fn rest(a: &GlassScrollArea) -> [f32; 2] {
    let mut a = a.clone();
    // A step is capped at 0.25 s, and `step` also covers the fade of the bars.
    for _ in 0..40 {
        a.step(0.25);
    }
    a.offset()
}

/// Random steps between glides, resizes and taps. Nothing here flicks, so every movement has a
/// fixed end, and a step must count from it.
#[test]
fn any_sequence_of_steps_counts_from_where_the_glide_ends() {
    use KeyCode::{Down, End, Home, Left, PageDown, PageUp, Right, Tab, Up};
    const DELTAS: [f32; 15] = [
        0.0,
        0.3,
        -0.3,
        40.0,
        -40.0,
        170.0,
        -170.0,
        1e9,
        -1e9,
        f32::MAX,
        -f32::MAX,
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
        1e-40,
    ];
    const CONTENTS: [f32; 7] = [0.0, 150.0, 200.0, 201.0, 700.0, 1000.0, 1e5];
    const VIEWS: [f32; 4] = [0.0, 100.0, 200.0, 400.0];
    const DTS: [f32; 7] = [0.0, 0.001, 0.016, 0.1, 5.0, -1.0, f32::NAN];
    let (mut taken, mut refused) = (0, 0);
    for seed in 1..=1500_u64 {
        let mut state = seed;
        let mut pick = |n: usize| {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1);
            (state >> 33) as usize % n
        };
        let (mut content, mut view) = ([CONTENT; 2], [VIEW; 2]);
        let mut a = area(content);
        for op in 0..60 {
            let delta = match pick(8) {
                0 | 1 => {
                    let delta = [DELTAS[pick(15)], DELTAS[pick(15)]];
                    Some((delta, None))
                }
                2 => {
                    let page = (view[1] - 40.0).max(40.0);
                    let (key, delta) = [
                        (Left, [-40.0, 0.0]),
                        (Right, [40.0, 0.0]),
                        (Up, [0.0, -40.0]),
                        (Down, [0.0, 40.0]),
                        (PageUp, [0.0, -page]),
                        (PageDown, [0.0, page]),
                        (Home, [0.0, -f32::MAX]),
                        (End, [0.0, f32::MAX]),
                        (Tab, [0.0, 0.0]),
                    ][pick(9)];
                    Some((delta, Some(key)))
                }
                3 => {
                    a.step(DTS[pick(7)]);
                    None
                }
                4 => {
                    content = [CONTENTS[pick(7)], CONTENTS[pick(7)]];
                    a.set_content(content);
                    None
                }
                5 => {
                    view = [VIEWS[pick(4)], VIEWS[pick(4)]];
                    a.set_bounds(UiRect::new(0.0, 0.0, view[0], view[1]));
                    None
                }
                6 => {
                    a.scroll_to([DELTAS[pick(15)], DELTAS[pick(15)]]);
                    None
                }
                _ => {
                    // A press on a bar, its track or the content, and straight up again.
                    let at = [0.0, 5.0, 50.0, 95.0, 193.0, 395.0];
                    let (x, y) = (at[pick(6)], at[pick(6)]);
                    a.on_pointer(PointerEvent::Down { x, y });
                    a.on_pointer(PointerEvent::Up { x, y });
                    None
                }
            };
            let end = rest(&a);
            let max = [0, 1].map(|i| (content[i] - view[i]).max(0.0));
            let at = format!("seed {seed} op {op} {content:?} {view:?} {end:?} {delta:?}");
            for (offset, max) in end.iter().zip(max) {
                assert!((0.0..=max).contains(offset), "{at}");
            }
            let Some((delta, key)) = delta else {
                continue;
            };
            let room = [0, 1].map(|i| {
                let (d, t) = (delta[i], end[i]);
                d.is_finite() && (d > 0.0 && t < max[i] || d < 0.0 && t > 0.0)
            });
            let mut alone = a.clone();
            let moved = match key {
                Some(key) => a.on_key(key),
                None => a.on_wheel(delta),
            };
            assert_eq!(moved, room[0] || room[1], "{at}");
            if moved {
                taken += 1;
            } else {
                refused += 1;
            }
            let new = rest(&a);
            for i in 0..2 {
                let want = if room[i] {
                    (end[i] + delta[i]).clamp(0.0, max[i])
                } else {
                    end[i]
                };
                assert!(
                    (new[i] - want).abs() < 0.1,
                    "{at}: {new:?}, axis {i} {want}"
                );
            }
            // An axis with no room keeps its glide, frame by frame.
            let mut after = a.clone();
            for _ in 0..8 {
                after.step(0.016);
                alone.step(0.016);
                for (i, room) in room.into_iter().enumerate() {
                    if !room {
                        assert_eq!(after.offset()[i], alone.offset()[i], "{at}");
                    }
                }
            }
        }
    }
    assert!(taken > 5000 && refused > 5000, "{taken} {refused}");
}
