//! Feeding the watches from captured frames: the mapping to window pixels, our
//! own presents, moves and pauses.

use super::*;
use crate::backdrop_feed::*;
use crate::sensor::BackdropEventKind::{self, Changed as Woke, Still};
use crate::sensor::WatchRect;
use crate::sensor::{Watch, WatchId};

const fn region(x: u32, y: u32, width: u32, height: u32) -> TextureRegion {
    TextureRegion {
        x,
        y,
        width,
        height,
    }
}

fn screen(x: i32, y: i32, width: i32, height: i32) -> ScreenRect {
    ScreenRect::from_xywh(x, y, width, height)
}

const fn area(x: f32, y: f32, width: f32, height: f32) -> WatchRect {
    WatchRect {
        x,
        y,
        width,
        height,
    }
}

#[test]
fn maps_frame_areas_to_window_pixels() {
    #[rustfmt::skip]
    let cases = [
        (screen(0, 0, 1920, 1200), screen(100, 50, 200, 100), region(110, 60, 20, 30), area(10.0, 10.0, 20.0, 30.0)),
        // A monitor at a negative origin.
        (screen(-1920, -200, 1920, 1200), screen(-1820, -100, 200, 100), region(110, 120, 5, 6), area(10.0, 20.0, 5.0, 6.0)),
        // Window partly off the monitor, at each side.
        (screen(0, 0, 1920, 1200), screen(-50, -40, 200, 100), region(0, 0, 10, 10), area(50.0, 40.0, 10.0, 10.0)),
        (screen(0, 0, 1920, 1200), screen(1900, 1190, 200, 100), region(1910, 1195, 10, 5), area(10.0, 5.0, 10.0, 5.0)),
        // Areas are never scaled, whatever the frame size.
        (screen(0, 0, 1920, 1200), screen(100, 100, 200, 100), region(110, 110, 20, 20), area(10.0, 10.0, 20.0, 20.0)),
        (screen(0, 0, 1920, 1200), screen(100, 100, 200, 100), region(110, 110, 20, 20), area(10.0, 10.0, 20.0, 20.0)),
        // Outside the window stays outside, without a halo.
        (screen(0, 0, 1920, 1200), screen(100, 100, 200, 100), region(80, 100, 20, 20), area(-20.0, 0.0, 20.0, 20.0)),
    ];
    for (monitor, window, dirty, expected) in cases {
        let got = changed_in_window(Some(&[dirty]), window, monitor, &[]);
        assert_eq!(got, Some(vec![expected]), "{monitor:?} {window:?}");
    }
    let (monitor, window) = (screen(0, 0, 1920, 1200), screen(0, 0, 9, 9));
    assert_eq!(changed_in_window(None, window, monitor, &[]), None);
    let none = changed_in_window(Some(&[]), window, monitor, &[]);
    assert_eq!(none, Some(Vec::new()));
}

const GLASS: TextureRegion = region(1400, 880, 160, 200);
/// A partial present inside the glass, in window pixels and in frame pixels.
const PARTIAL_LOCAL: (i32, i32, i32, i32) = (10, 20, 50, 40);
const PARTIAL: TextureRegion = region(1410, 900, 50, 40);

fn left_of_echo(dirty: &[TextureRegion]) -> Vec<WatchRect> {
    let monitor = screen(0, 0, 1920, 1200);
    let window = screen(1400, 880, 160, 200);
    changed_in_window(Some(dirty), window, monitor, &[GLASS, PARTIAL]).expect("areas")
}

#[test]
fn drops_our_echo_and_nothing_else() {
    let other = region(8, 893, 926, 21);
    // As measured: the glass split into bands by another area.
    let bands = [
        region(1400, 880, 160, 13),
        region(1400, 893, 160, 21),
        region(1400, 914, 160, 166),
    ];
    let echoes: [&[TextureRegion]; 5] = [
        &[GLASS],
        &[PARTIAL],
        &bands,
        // Side by side, and overlapping.
        &[region(1400, 880, 70, 200), region(1470, 880, 90, 200)],
        &[region(1400, 880, 160, 150), region(1400, 950, 160, 130)],
    ];
    for echo in echoes {
        assert!(left_of_echo(echo).is_empty(), "{echo:?}");
        let mut with_other = echo.to_vec();
        with_other.insert(1.min(echo.len()), other);
        assert_eq!(left_of_echo(&with_other).len(), 1, "{echo:?}");
    }
    let real: [&[TextureRegion]; 10] = [
        &[region(1400, 880, 160, 199)],
        &[region(1400, 880, 161, 200)],
        &[region(1401, 880, 160, 200)],
        &[region(1410, 900, 49, 40)],
        // A gap of 1 px between bands, between columns, and one pixel missing.
        &[region(1400, 880, 160, 13), region(1400, 894, 160, 186)],
        &[region(1400, 880, 70, 200), region(1471, 880, 89, 200)],
        &[region(1400, 880, 160, 199), region(1400, 1079, 159, 1)],
        // Bands of a smaller and of a shifted rectangle.
        &[region(1400, 880, 160, 100), region(1400, 980, 160, 99)],
        &[region(1400, 881, 160, 100), region(1400, 981, 160, 100)],
        &[other],
    ];
    for dirty in real {
        assert_eq!(left_of_echo(dirty).len(), dirty.len(), "{dirty:?}");
    }
    // Beside the whole echo, a smaller change under the glass is kept.
    let small = region(1500, 1000, 20, 20);
    assert_eq!(left_of_echo(&[GLASS, small]).len(), 1);
    assert_eq!(left_of_echo(&[small, PARTIAL]).len(), 1);
}

/// A watched window at rest, driven with a clock of its own.
struct Rig {
    feed: WatchFeed,
    now: Instant,
    window: ScreenRect,
}

const ID: WatchId = WatchId(1);
const REST: Duration = Duration::from_millis(100);

impl Rig {
    fn new() -> Self {
        let now = Instant::now();
        let mut rig = Self {
            feed: WatchFeed::default(),
            now,
            window: screen(1400, 880, 160, 200),
        };
        let watch = Watch::new(WatchRect::ALL, REST);
        assert!(rig.feed.state.set(ID, Some(watch), now));
        rig.frame(Some(&[]));
        assert_eq!(rig.wait(), [Still]);
        rig
    }

    fn note(&mut self, frame: Option<Option<&[TextureRegion]>>) {
        self.now += Duration::from_millis(1);
        let monitor = screen(0, 0, 1920, 1200);
        let frame = frame.map(|dirty| (dirty, monitor, (1920, 1200)));
        self.feed.note(self.now, self.window, frame);
    }

    fn frame(&mut self, dirty: Option<&[TextureRegion]>) {
        self.note(Some(dirty));
    }

    fn present(&mut self, partial: bool) {
        let (x, y, w, h) = PARTIAL_LOCAL;
        self.feed
            .presented(self.window, partial.then(|| screen(x, y, w, h)));
    }

    fn poll(&mut self) -> Vec<BackdropEventKind> {
        self.now += Duration::from_millis(1);
        self.feed.poll(self.now).iter().map(|e| e.kind).collect()
    }

    fn wait(&mut self) -> Vec<BackdropEventKind> {
        self.now += REST;
        self.poll()
    }
}

#[test]
fn echo_is_excused_for_two_frames_after_a_present() {
    let other: &[TextureRegion] = &[region(8, 8, 50, 50)];
    for (partial, echo) in [(false, GLASS), (true, GLASS), (true, PARTIAL)] {
        // The echo alone, first or second.
        for queued in [0, 1] {
            let mut rig = Rig::new();
            rig.present(partial);
            for _ in 0..queued {
                rig.frame(Some(other));
            }
            rig.frame(Some(&[echo]));
            assert_eq!(rig.poll(), [], "{partial} {echo:?} {queued}");
        }
        // A third frame, or one without a present, is real.
        let mut rig = Rig::new();
        rig.frame(Some(&[echo]));
        assert_eq!(rig.poll(), [Woke]);
        assert_eq!(rig.wait(), [Still]);
        rig.present(partial);
        rig.frame(Some(other));
        rig.frame(Some(other));
        rig.frame(Some(&[echo]));
        assert_eq!(rig.poll(), [Woke]);
    }
    // A partial rectangle is excused only after a partial present.
    let mut rig = Rig::new();
    rig.present(false);
    rig.frame(Some(&[PARTIAL]));
    assert_eq!(rig.poll(), [Woke]);
}

#[test]
fn presenting_all_the_time_neither_wakes_nor_delays_still() {
    let mut rig = Rig::new();
    for _ in 0..300 {
        rig.present(false);
        rig.present(false);
        rig.frame(Some(&[GLASS]));
        assert_eq!(rig.poll(), []);
    }
    // A video under the glass keeps counting while we present.
    let video: &[TextureRegion] = &[region(1420, 900, 100, 80), GLASS];
    rig.frame(Some(video));
    assert_eq!(rig.poll(), [Woke]);
    for _ in 0..300 {
        rig.present(false);
        rig.frame(Some(video));
        assert_eq!(rig.poll(), []);
    }
    // Only echoes from here on, for longer than the rest time.
    for _ in 0..120 {
        rig.present(false);
        rig.frame(Some(&[GLASS]));
    }
    assert_eq!(rig.poll(), [Still]);
}

#[test]
fn move_resize_and_missing_areas_count_as_everything() {
    let moved = [screen(1401, 880, 160, 200), screen(1400, 880, 161, 200)];
    for window in moved {
        for frame in [None, Some(Some(&[] as &[TextureRegion]))] {
            let mut rig = Rig::new();
            rig.window = window;
            rig.note(frame);
            assert_eq!(rig.poll(), [Woke], "{window:?} {frame:?}");
            assert_eq!(rig.wait(), [Still]);
            rig.note(frame);
            assert_eq!(rig.poll(), [], "same rect again");
        }
    }
    let mut rig = Rig::new();
    rig.note(None);
    assert_eq!(rig.poll(), [], "no frame, nothing moved");
    rig.present(false);
    rig.frame(None);
    assert_eq!(rig.poll(), [Woke], "no areas, even after a present");
}

#[test]
fn a_paused_window_says_nothing_and_starts_afresh() {
    // Paused while resting and while a Still is owed.
    for busy in [false, true] {
        let mut rig = Rig::new();
        if busy {
            rig.frame(Some(&[GLASS]));
            assert_eq!(rig.poll(), [Woke]);
        }
        rig.present(false);
        rig.feed.pause();
        assert_eq!(rig.wait(), []);
        assert_eq!(rig.wait(), []);
        // Drawn again, with a frame that lists what an echo would.
        rig.frame(Some(&[GLASS]));
        assert_eq!(rig.poll(), if busy { vec![] } else { vec![Woke] });
        assert_eq!(rig.wait(), [Still]);
    }
}

#[test]
fn without_watches_nothing_is_stored() {
    let mut feed = WatchFeed::default();
    let window = screen(0, 0, 100, 100);
    feed.presented(window, None);
    feed.note(Instant::now(), window, Some((None, window, (100, 100))));
    feed.pause();
    assert!(feed.noted.is_none() && feed.echo.is_none());
    assert!(feed.poll(Instant::now()).is_empty());
}

#[test]
fn echo_is_clipped_to_the_frame() {
    // The frame is smaller than the monitor, or the window hangs off it.
    let cases = [
        (
            screen(1200, 100, 200, 100),
            (1280, 720),
            region(1200, 100, 80, 100),
        ),
        (
            screen(-50, 100, 200, 100),
            (1920, 1200),
            region(0, 100, 150, 100),
        ),
        (
            screen(100, 100, 200, 100),
            (3840, 2400),
            region(100, 100, 200, 100),
        ),
    ];
    for (window, size, echo) in cases {
        let mut rig = Rig::new();
        rig.window = window;
        rig.frame(Some(&[]));
        rig.poll();
        assert_eq!(rig.wait(), [Still]);
        rig.present(false);
        let monitor = screen(0, 0, 1920, 1200);
        let dirty: &[TextureRegion] = &[echo];
        rig.feed
            .note(rig.now, window, Some((Some(dirty), monitor, size)));
        assert_eq!(rig.poll(), [], "{window:?} {size:?}");
    }
}

/// Every rectangle of whole pixels within a `side` x `side` square.
fn rects(side: u32) -> Vec<TextureRegion> {
    let spans: Vec<(u32, u32)> = (0..side)
        .flat_map(|from| (1..=side - from).map(move |len| (from, len)))
        .collect();
    spans
        .iter()
        .flat_map(|&(x, w)| spans.iter().map(move |&(y, h)| region(x, y, w, h)))
        .collect()
}

fn holds(a: TextureRegion, x: u32, y: u32) -> bool {
    x >= a.x && x < a.x + a.width && y >= a.y && y < a.y + a.height
}

/// Which areas are the echo of `rect`, counted pixel by pixel.
fn counted_echo(rect: TextureRegion, dirty: &[TextureRegion]) -> usize {
    let pixels = |a: TextureRegion| {
        (a.y..a.y + a.height).flat_map(move |y| (a.x..a.x + a.width).map(move |x| (x, y)))
    };
    let inside = |a: TextureRegion| pixels(a).all(|(x, y)| holds(rect, x, y));
    let split = pixels(rect).all(|(x, y)| {
        dirty
            .iter()
            .any(|&a| a != rect && inside(a) && holds(a, x, y))
    });
    dirty
        .iter()
        .filter(|&&a| a == rect || split && inside(a))
        .count()
}

fn left_for(rect: TextureRegion, dirty: &[TextureRegion]) -> usize {
    let monitor = screen(0, 0, 100, 100);
    changed_in_window(Some(dirty), monitor, monitor, &[rect])
        .expect("areas")
        .len()
}

#[test]
fn echo_matches_pixel_counting_for_every_small_arrangement() {
    // A 3x3 rectangle in a 4x4 frame, so areas also stick out of it.
    let rect = region(1, 1, 3, 3);
    let all = rects(4);
    let mut checked = 0;
    for (i, &a) in all.iter().enumerate() {
        for (j, &b) in all.iter().enumerate().skip(i) {
            for &c in all.iter().skip(j) {
                let dirty = [c, a, b];
                let expected = dirty.len() - counted_echo(rect, &dirty);
                assert_eq!(left_for(rect, &dirty), expected, "{dirty:?}");
                checked += 1;
            }
        }
    }
    assert_eq!(checked, 100 * 101 * 102 / 6);
}

#[test]
fn echo_matches_pixel_counting_for_many_pieces() {
    let rect = region(0, 0, 6, 6);
    let all = rects(6);
    let mut seed = 1u64;
    let mut next = move |below: usize| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        (seed >> 33) as usize % below
    };
    let (mut echoes, mut real) = (0, 0);
    for _ in 0..20_000 {
        let dirty: Vec<_> = (0..1 + next(14)).map(|_| all[next(all.len())]).collect();
        let found = counted_echo(rect, &dirty);
        assert_eq!(left_for(rect, &dirty), dirty.len() - found, "{dirty:?}");
        if found == 0 {
            real += 1;
        } else {
            echoes += 1;
        }
    }
    assert!(echoes > 1000 && real > 1000, "{echoes} {real}");
    // Four pieces around a hole: every edge is covered, the middle is not.
    let ring = [
        region(0, 0, 4, 2),
        region(4, 0, 2, 4),
        region(2, 4, 4, 2),
        region(0, 2, 2, 4),
    ];
    assert_eq!(left_for(rect, &ring), 4);
}

#[test]
fn a_whole_and_a_split_echo_in_one_list_are_both_ours() {
    // Lists of skipped frames are appended to each other.
    let split = [region(1400, 880, 160, 13), region(1400, 893, 160, 187)];
    for dirty in [
        [GLASS, split[0], split[1]],
        [split[0], split[1], GLASS],
        [GLASS, GLASS, GLASS],
    ] {
        assert!(left_of_echo(&dirty).is_empty(), "{dirty:?}");
    }
}

#[test]
fn echo_is_found_on_any_monitor_with_the_window_off_any_edge() {
    let (width, height) = (1920, 1200);
    let mut checked = 0;
    for (mx, my) in [(0, 0), (-1920, -200), (1920, 37)] {
        for dx in [-100, 0, 700, 1820] {
            for dy in [-100, 0, 500, 1100] {
                let monitor = screen(mx, my, width, height);
                let window = screen(mx + dx, my + dy, 200, 200);
                // The visible part, in frame pixels.
                let (left, top) = (dx.max(0), dy.max(0));
                let (right, bottom) = ((dx + 200).min(width), (dy + 200).min(height));
                let glass = region(
                    left as u32,
                    top as u32,
                    (right - left) as u32,
                    (bottom - top) as u32,
                );
                let partial = region(glass.x + 10, glass.y + 20, 50, 40);
                let local = screen(left - dx + 10, top - dy + 20, 50, 40);
                for (echo, part) in [(glass, None), (glass, Some(local)), (partial, Some(local))] {
                    for (cut, expected) in [(0, vec![]), (1, vec![Woke])] {
                        let mut rig = Rig::new();
                        rig.window = window;
                        rig.frame(Some(&[]));
                        rig.poll();
                        assert_eq!(rig.wait(), [Still]);
                        rig.feed.presented(window, part);
                        let dirty = [TextureRegion {
                            width: echo.width - cut,
                            ..echo
                        }];
                        let frame = (Some(&dirty[..]), monitor, (1920, 1200));
                        rig.feed.note(rig.now, window, Some(frame));
                        assert_eq!(rig.poll(), expected, "{monitor:?} {window:?} {dirty:?}");
                        checked += 1;
                    }
                }
            }
        }
    }
    assert_eq!(checked, 3 * 4 * 4 * 3 * 2);
}

#[test]
fn a_pause_without_watches_does_not_outlast_the_next_draw() {
    let mut feed = WatchFeed::default();
    let window = screen(0, 0, 100, 100);
    let now = Instant::now();
    feed.pause();
    feed.note(now, window, None);
    assert!(
        feed.state
            .set(ID, Some(Watch::new(WatchRect::ALL, REST)), now)
    );
    assert_eq!(feed.poll(now + REST).len(), 1);
}
