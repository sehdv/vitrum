//! Watch rules: when a watched area counts as changed or still.

use std::time::{Duration, Instant};
use vitrum::BackdropEventKind::{self, Changed as C, Still as S};
use vitrum::{Changed, Watch, WatchId, WatchRect, WatchState};

const WIN: (u32, u32) = (800, 600);
const STILL: Duration = Duration::from_millis(500);

fn rect(x: f32, y: f32, width: f32, height: f32) -> WatchRect {
    WatchRect {
        x,
        y,
        width,
        height,
    }
}

fn watch(r: WatchRect) -> Watch {
    Watch::new(r, STILL)
}

struct Rig {
    state: WatchState,
    t0: Instant,
}

impl Rig {
    fn new() -> Self {
        Self {
            state: WatchState::default(),
            t0: Instant::now(),
        }
    }

    /// A rig whose watch 1 has already reported its first Still (at 500 ms).
    fn resting(w: Watch) -> Self {
        let mut rig = Self::new();
        rig.set(0, 1, Some(w));
        assert_eq!(rig.poll(500), [(1, S)]);
        rig
    }

    fn at(&self, ms: u64) -> Instant {
        self.t0 + Duration::from_millis(ms)
    }

    fn set(&mut self, ms: u64, id: u32, w: Option<Watch>) -> bool {
        let now = self.at(ms);
        self.state.set(WatchId(id), w, now)
    }

    fn note(&mut self, ms: u64, areas: &[WatchRect]) {
        let now = self.at(ms);
        self.state.note(now, WIN, Changed::Areas(areas));
    }

    fn poll_at(&mut self, now: Instant) -> Vec<(u32, BackdropEventKind)> {
        self.state
            .poll(now)
            .iter()
            .map(|e| (e.id.0, e.kind))
            .collect()
    }

    fn poll(&mut self, ms: u64) -> Vec<(u32, BackdropEventKind)> {
        let now = self.at(ms);
        self.poll_at(now)
    }

    /// Whether the noted change woke the resting watch 1.
    fn woke(&mut self, window: (u32, u32), changed: Changed<'_>) -> bool {
        let now = self.at(1000);
        self.state.note(now, window, changed);
        let events = self.poll(1000);
        assert!(events.is_empty() || events == [(1, C)], "{events:?}");
        !events.is_empty()
    }
}

#[test]
fn a_new_watch_reports_one_still_and_no_changed() {
    let mut rig = Rig::new();
    assert!(rig.state.is_empty());
    assert_eq!(rig.state.next_due(), None);
    assert!(rig.set(0, 1, Some(watch(WatchRect::ALL))));
    assert!(!rig.state.is_empty());
    assert_eq!(rig.state.next_due(), Some(rig.at(500)));
    let just_before = rig.at(500) - Duration::from_nanos(1);
    assert_eq!(rig.poll_at(just_before), []);
    assert_eq!(rig.poll(500), [(1, S)]);
    assert_eq!(rig.poll(500), []);
    assert_eq!(rig.poll(100_000), []);
    assert_eq!(rig.state.next_due(), None);
}

#[test]
fn a_video_gives_one_changed_and_one_still() {
    let mut rig = Rig::resting(watch(rect(0.0, 0.0, 100.0, 100.0)));
    let frame = [rect(10.0, 10.0, 50.0, 50.0)];
    rig.note(1000, &frame);
    assert_eq!(rig.state.next_due(), Some(rig.at(1000)));
    assert_eq!(rig.poll(1000), [(1, C)]);
    for ms in (1033..3000).step_by(33) {
        rig.note(ms, &frame);
        assert_eq!(rig.poll(ms), []);
    }
    // Changes that do not count leave the deadline where it is.
    rig.note(3200, &[rect(0.0, 0.0, 3.0, 5.0)]);
    rig.note(3300, &[rect(400.0, 400.0, 50.0, 50.0)]);
    rig.note(3400, &[]);
    let last = 1033 + 33 * ((2999 - 1033) / 33);
    assert_eq!(rig.state.next_due(), Some(rig.at(last + 500)));
    assert_eq!(rig.poll(last + 499), []);
    assert_eq!(rig.poll(last + 500), [(1, S)]);
    assert_eq!(rig.poll(60_000), []);
}

#[test]
fn changed_and_still_in_one_poll() {
    // Resting, then a change that settled before anybody polled.
    let mut rig = Rig::resting(watch(WatchRect::ALL));
    rig.note(1000, &[rect(0.0, 0.0, 10.0, 10.0)]);
    assert_eq!(rig.poll(5000), [(1, C)]);
    // Due at once: a time before the last poll would be ignored.
    assert_eq!(rig.state.next_due(), Some(rig.at(5000)));
    assert_eq!(rig.poll(5000), [(1, S)]);

    // Busy, at rest, busy again, all between two polls.
    rig.note(6000, &[rect(0.0, 0.0, 10.0, 10.0)]);
    assert_eq!(rig.poll(6000), [(1, C)]);
    rig.note(9000, &[rect(0.0, 0.0, 10.0, 10.0)]);
    assert_eq!(rig.poll(9000), []);
    assert_eq!(rig.poll(9500), [(1, S)]);
}

#[test]
fn which_changes_count() {
    let r = rect(100.0, 100.0, 200.0, 200.0);
    let cases: &[(&str, &[WatchRect], bool)] = &[
        ("nothing", &[], false),
        ("15 px", &[rect(100.0, 100.0, 3.0, 5.0)], false),
        ("16 px", &[rect(100.0, 100.0, 4.0, 4.0)], true),
        ("same spot twice", &[rect(100.0, 100.0, 2.0, 5.0); 2], false),
        (
            "nested",
            &[rect(100.0, 100.0, 3.0, 5.0), rect(101.0, 101.0, 1.0, 1.0)],
            false,
        ),
        (
            "half over",
            &[rect(100.0, 100.0, 2.0, 6.0), rect(101.0, 100.0, 2.0, 6.0)],
            true,
        ),
        (
            "half over, short",
            &[rect(100.0, 100.0, 2.0, 5.0), rect(101.0, 100.0, 2.0, 5.0)],
            false,
        ),
        (
            "apart",
            &[rect(100.0, 100.0, 2.0, 4.0), rect(200.0, 200.0, 2.0, 4.0)],
            true,
        ),
        (
            "apart in one column",
            &[rect(100.0, 100.0, 2.0, 4.0), rect(100.0, 200.0, 2.0, 4.0)],
            true,
        ),
        (
            "touching",
            &[rect(100.0, 100.0, 2.0, 4.0), rect(102.0, 100.0, 2.0, 4.0)],
            true,
        ),
        ("fractions", &[rect(100.25, 100.0, 6.4, 2.5)], true),
        ("fractions, short", &[rect(100.0, 100.0, 6.25, 2.5)], false),
        ("outside the rect", &[rect(0.0, 0.0, 100.0, 600.0)], false),
        ("mostly outside", &[rect(97.0, 100.0, 6.0, 5.0)], false),
        ("enough inside", &[rect(96.0, 100.0, 8.0, 4.0)], true),
        ("covering", &[rect(-1e9, -1e9, 2e9, 2e9)], true),
        ("negative size", &[rect(150.0, 150.0, -50.0, -50.0)], false),
        ("nan", &[rect(f32::NAN, 100.0, 50.0, 50.0)], false),
        (
            "infinite",
            &[rect(100.0, 100.0, f32::INFINITY, 50.0)],
            false,
        ),
        (
            "bad beside good",
            &[rect(f32::NAN, 0.0, 1.0, 1.0), rect(100.0, 100.0, 4.0, 4.0)],
            true,
        ),
    ];
    for (name, areas, counts) in cases {
        let mut rig = Rig::resting(watch(r));
        assert_eq!(rig.woke(WIN, Changed::Areas(areas)), *counts, "{name}");
    }
}

#[test]
fn rects_are_clipped_to_the_window() {
    let cases: &[(&str, WatchRect, (u32, u32), bool)] = &[
        ("all", WatchRect::ALL, WIN, true),
        ("all, tiny window", WatchRect::ALL, (4, 4), true),
        ("all, huge window", WatchRect::ALL, (100_000, 100_000), true),
        ("all, under the threshold", WatchRect::ALL, (5, 3), false),
        ("all, no window", WatchRect::ALL, (0, 0), false),
        ("partly outside", rect(-50.0, -50.0, 54.0, 54.0), WIN, true),
        ("sliver inside", rect(797.0, 0.0, 100.0, 5.0), WIN, false),
        ("wholly outside", rect(900.0, 0.0, 100.0, 100.0), WIN, false),
    ];
    for &(name, r, window, counts) in cases {
        let mut rig = Rig::resting(watch(r));
        assert_eq!(
            rig.woke(window, Changed::Everything),
            counts,
            "{name}, everything"
        );
        let mut rig = Rig::resting(watch(r));
        let areas = [rect(0.0, 0.0, 200_000.0, 200_000.0)];
        assert_eq!(
            rig.woke(window, Changed::Areas(&areas)),
            counts,
            "{name}, area"
        );
    }
}

#[test]
fn threshold_is_the_watches_own() {
    for (min, side, counts) in [
        (0, 1.0, true),
        (1, 1.0, true),
        (2, 1.0, false),
        (100, 10.0, true),
        (101, 10.0, false),
        (u32::MAX, 500.0, false),
    ] {
        let mut rig = Rig::resting(Watch {
            min_change_px: min,
            ..watch(WatchRect::ALL)
        });
        let areas = [rect(0.0, 0.0, side, side)];
        assert_eq!(
            rig.woke(WIN, Changed::Areas(&areas)),
            counts,
            "min {min}, side {side}"
        );
    }
    // Not summed over frames.
    let mut rig = Rig::resting(watch(WatchRect::ALL));
    rig.note(600, &[rect(0.0, 0.0, 3.0, 3.0)]);
    rig.note(700, &[rect(10.0, 0.0, 3.0, 3.0)]);
    assert_eq!(rig.poll(700), []);
}

#[test]
fn empty_and_non_finite_rects_never_fire() {
    let bad = [
        rect(0.0, 0.0, 0.0, 10.0),
        rect(0.0, 0.0, 10.0, 0.0),
        rect(50.0, 50.0, -10.0, 10.0),
        rect(50.0, 50.0, 10.0, -10.0),
        rect(f32::NAN, 0.0, 10.0, 10.0),
        rect(0.0, f32::INFINITY, 10.0, 10.0),
        rect(0.0, 0.0, f32::INFINITY, 10.0),
        rect(0.0, 0.0, 10.0, f32::NAN),
    ];
    for r in bad {
        let mut rig = Rig::new();
        assert!(rig.set(0, 1, Some(watch(r))));
        assert!(!rig.state.is_empty());
        assert_eq!(rig.state.next_due(), None, "{r:?}");
        assert_eq!(rig.poll(10_000), [], "{r:?}");
        let now = rig.at(11_000);
        rig.state.note(now, WIN, Changed::Everything);
        assert_eq!(rig.state.next_due(), None, "{r:?}");
        assert_eq!(rig.poll(20_000), [], "{r:?}");
    }
    // Outside the window is not empty: the first Still comes.
    let mut rig = Rig::resting(watch(rect(-500.0, -500.0, 10.0, 10.0)));
    assert_eq!(rig.poll(9000), []);
}

#[test]
fn still_after_is_limited() {
    for (asked, used) in [
        (Duration::ZERO, Duration::from_millis(16)),
        (Duration::from_millis(15), Duration::from_millis(16)),
        (Duration::from_millis(17), Duration::from_millis(17)),
        (Duration::from_secs(7200), Duration::from_secs(3600)),
        (Duration::MAX, Duration::from_secs(3600)),
    ] {
        let mut rig = Rig::new();
        rig.set(0, 1, Some(Watch::new(WatchRect::ALL, asked)));
        assert_eq!(rig.state.next_due(), Some(rig.t0 + used), "{asked:?}");
        assert_eq!(rig.poll_at(rig.t0 + used), [(1, S)], "{asked:?}");
    }
}

#[test]
fn setting_again() {
    let base = watch(rect(0.0, 0.0, 100.0, 100.0));
    // The same watch changes nothing, at rest or busy; a new threshold neither.
    for same in [
        base,
        Watch {
            min_change_px: 1000,
            ..base
        },
    ] {
        let mut rig = Rig::new();
        rig.set(0, 1, Some(base));
        rig.set(400, 1, Some(same));
        assert_eq!(rig.poll(500), [(1, S)]);
        rig.set(600, 1, Some(same));
        assert_eq!(rig.state.next_due(), None);
        assert_eq!(rig.poll(5000), []);
    }
    // The new threshold is used.
    let mut rig = Rig::resting(base);
    rig.set(
        600,
        1,
        Some(Watch {
            min_change_px: 1000,
            ..base
        }),
    );
    rig.note(700, &[rect(0.0, 0.0, 20.0, 20.0)]);
    assert_eq!(rig.poll(700), []);
    // A new rect or time starts anew, without a Changed.
    for new in [
        watch(rect(0.0, 0.0, 101.0, 100.0)),
        Watch::new(base.rect, Duration::from_millis(501)),
    ] {
        let mut rig = Rig::resting(base);
        rig.note(600, &[rect(0.0, 0.0, 20.0, 20.0)]);
        rig.set(1000, 1, Some(new));
        assert_eq!(rig.poll(1000), []);
        assert_eq!(rig.poll(2000), [(1, S)]);
    }
    // None removes.
    let mut rig = Rig::new();
    rig.set(0, 1, Some(base));
    assert!(rig.set(1, 1, None));
    assert!(rig.set(1, 99, None));
    assert!(rig.state.is_empty());
    assert_eq!(rig.state.next_due(), None);
    assert_eq!(rig.poll(5000), []);
}

#[test]
fn at_most_64_watches() {
    let mut rig = Rig::new();
    for id in 0..64 {
        assert!(rig.set(0, id, Some(watch(WatchRect::ALL))));
    }
    assert!(!rig.set(0, 64, Some(watch(WatchRect::ALL))));
    assert!(rig.set(0, 63, Some(watch(rect(0.0, 0.0, 9.0, 9.0)))));
    assert_eq!(rig.poll(500).len(), 64);
    assert!(rig.set(600, 0, None));
    assert!(rig.set(600, 64, Some(watch(WatchRect::ALL))));
    assert!(!rig.set(600, 65, Some(watch(WatchRect::ALL))));
}

#[test]
fn events_come_in_id_order_and_next_due_is_the_earliest() {
    let mut rig = Rig::new();
    for (id, ms) in [(7, 300), (u32::MAX, 100), (0, 200)] {
        rig.set(
            0,
            id,
            Some(Watch::new(WatchRect::ALL, Duration::from_millis(ms))),
        );
    }
    assert_eq!(rig.state.next_due(), Some(rig.at(100)));
    assert_eq!(rig.poll(1000), [(0, S), (7, S), (u32::MAX, S)]);
}

#[test]
fn time_running_backwards_changes_nothing() {
    let mut rig = Rig::resting(watch(WatchRect::ALL));
    let areas = [rect(0.0, 0.0, 20.0, 20.0)];
    // Older than the last poll: ignored.
    rig.note(400, &areas);
    assert_eq!(rig.state.next_due(), None);
    rig.note(1000, &areas);
    assert_eq!(rig.poll(999), []);
    assert_eq!(rig.poll(1000), [(1, C)]);
    rig.note(900, &areas);
    assert_eq!(rig.state.next_due(), Some(rig.at(1500)));
    assert_eq!(rig.poll(2000), [(1, S)]);
    // A watch set with an old time starts at the latest one.
    rig.set(0, 2, Some(watch(WatchRect::ALL)));
    assert_eq!(rig.state.next_due(), Some(rig.at(2500)));
}

#[test]
fn random_runs_alternate_and_match_next_due() {
    for seed in 1..50_u64 {
        let mut x = seed;
        let mut next = |n: u64| {
            x = x.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            (x >> 33) % n
        };
        let mut rig = Rig::new();
        rig.set(0, 1, Some(watch(WatchRect::ALL)));
        let (mut ms, mut last) = (0, C);
        for _ in 0..300 {
            ms += next(400);
            let events = match next(3) {
                0 => {
                    let side = next(8) as f32;
                    rig.note(ms, &[rect(0.0, 0.0, side, side)]);
                    Vec::new()
                }
                1 => rig.poll(ms),
                _ => match rig.state.next_due() {
                    Some(due) => {
                        assert_eq!(
                            rig.poll_at(due - Duration::from_nanos(1)),
                            [],
                            "seed {seed}"
                        );
                        let due = due.max(rig.at(ms));
                        ms = due.duration_since(rig.t0).as_millis() as u64;
                        let events = rig.poll_at(due);
                        assert_eq!(events.len(), 1, "seed {seed}");
                        events
                    }
                    None => Vec::new(),
                },
            };
            for (_, kind) in events {
                assert_ne!(kind, last, "seed {seed}");
                last = kind;
            }
        }
    }
}

// Attack tests: the answers come from counting cells and from a model of the rules.

/// A small repeatable random number source.
fn dice(seed: u64) -> impl FnMut(u64) -> u64 {
    let mut x = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    move |n| {
        x = x.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        (x >> 33) % n
    }
}

/// A rect on half pixels, sometimes outside, empty or inverted.
fn some_rect(next: &mut impl FnMut(u64) -> u64) -> WatchRect {
    let mut half = |lo: i64, n: u64| (lo + next(n) as i64) as f32 / 2.0;
    rect(half(-8, 32), half(-8, 32), half(-2, 20), half(-2, 20))
}

fn holds(r: WatchRect, x: f32, y: f32) -> bool {
    r.width > 0.0 && r.height > 0.0 && x > r.x && x < r.x + r.width && y > r.y && y < r.y + r.height
}

#[test]
fn areas_match_a_count_of_cells() {
    let (mut cases, mut counted) = (0, 0);
    for seed in 0..6000_u64 {
        let mut next = dice(seed);
        let window = (next(14) as u32, next(14) as u32);
        let watched = some_rect(&mut next);
        if watched.width <= 0.0 || watched.height <= 0.0 {
            continue;
        }
        let mut areas: Vec<WatchRect> = (0..next(9)).map(|_| some_rect(&mut next)).collect();
        let screen = rect(0.0, 0.0, window.0 as f32, window.1 as f32);
        // Cells of half a pixel; their centres decide.
        let cells = (0..28 * 28)
            .filter(|i| {
                let (x, y) = ((i % 28) as f32 / 2.0 + 0.25, (i / 28) as f32 / 2.0 + 0.25);
                holds(screen, x, y) && holds(watched, x, y) && areas.iter().any(|&a| holds(a, x, y))
            })
            .count() as u32;
        let px = cells / 4;
        for (min, counts) in [(px, cells >= 4), (px + 1, false)] {
            for _ in 0..2 {
                let mut rig = Rig::resting(Watch {
                    min_change_px: min,
                    ..watch(watched)
                });
                assert_eq!(
                    rig.woke(window, Changed::Areas(&areas)),
                    counts,
                    "seed {seed}, min {min}, {watched:?} in {window:?}: {areas:?}"
                );
                areas.reverse();
                cases += 1;
            }
        }
        counted += u32::from(cells >= 4);
    }
    assert!(cases > 8000 && counted > 300, "{cases} {counted}");
}

#[test]
fn many_small_areas_add_up() {
    let dots: Vec<WatchRect> = (0..2000)
        .map(|i| rect((i % 800) as f32, (i % 600) as f32, 1.0, 1.0))
        .collect();
    for (n, counts) in [(15, false), (16, true), (2000, true)] {
        let mut rig = Rig::resting(watch(WatchRect::ALL));
        assert_eq!(rig.woke(WIN, Changed::Areas(&dots[..n])), counts, "{n}");
    }
}

#[test]
fn odd_numbers_in_a_rect() {
    let values = [
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
        f32::MAX,
        f32::MIN,
        f32::MIN_POSITIVE,
        -0.0,
        0.0,
        -1.0,
        1e9,
        5.0,
    ];
    let mut cases = 0;
    for x in values {
        for y in values {
            for width in values {
                for height in values {
                    let r = rect(x, y, width, height);
                    let fires = [x, y, width, height].iter().all(|v| v.is_finite())
                        && width > 0.0
                        && height > 0.0;
                    let mut rig = Rig::new();
                    rig.set(0, 1, Some(watch(r)));
                    let now = rig.at(0);
                    rig.state.note(now, WIN, Changed::Areas(&[r]));
                    let expected = if fires { vec![(1, S)] } else { Vec::new() };
                    assert_eq!(rig.poll(500), expected, "{r:?}");
                    cases += 1;
                }
            }
        }
    }
    assert_eq!(cases, 11 * 11 * 11 * 11);
}

struct Model {
    rect: WatchRect,
    still: Duration,
    min: u32,
    last_change: Instant,
    told_still: bool,
    owes_changed: bool,
}

impl Model {
    fn fires(&self) -> bool {
        self.rect.width > 0.0 && self.rect.height > 0.0
    }

    /// The first instant, not before `clock`, at which this watch has an event.
    fn due(&self, clock: Instant) -> Option<Instant> {
        if !self.fires() {
            None
        } else if self.told_still {
            self.owes_changed.then_some(clock)
        } else {
            Some((self.last_change + self.still).max(clock))
        }
    }
}

#[test]
fn random_runs_match_a_model_of_the_rules() {
    let rects = [
        WatchRect::ALL,
        rect(0.0, 0.0, 10.0, 10.0),
        rect(20.0, 20.0, 10.0, 10.0),
        rect(5.0, 5.0, 0.0, 10.0),
    ];
    let stills = [0, 16, 100, 700].map(Duration::from_millis);
    let (mut changed, mut still, mut past_due) = (0, 0, 0);
    for seed in 0..400_u64 {
        let mut next = dice(seed);
        let mut state = WatchState::default();
        let mut model = std::collections::BTreeMap::<u32, Model>::new();
        let t0 = Instant::now();
        let mut clock = t0;
        for step in 0..200 {
            let at = format!("seed {seed}, step {step}");
            // Now and then a time from the past.
            let now = if next(6) == 0 {
                t0 + (clock - t0) / 2
            } else {
                clock + Duration::from_millis(next(300))
            };
            let past = now < clock;
            match next(4) {
                0 => {
                    let id = next(3) as u32;
                    let new = (next(4) > 0).then(|| Watch {
                        min_change_px: [0, 16, 64][next(3) as usize],
                        ..Watch::new(rects[next(4) as usize], stills[next(4) as usize])
                    });
                    assert!(state.set(WatchId(id), new, now), "{at}");
                    clock = clock.max(now);
                    match new {
                        None => {
                            model.remove(&id);
                        }
                        Some(w) => {
                            let kept = w.still_after.max(Duration::from_millis(16));
                            match model.get_mut(&id) {
                                Some(m) if m.rect == w.rect && m.still == kept => {
                                    m.min = w.min_change_px;
                                }
                                _ => {
                                    model.insert(
                                        id,
                                        Model {
                                            rect: w.rect,
                                            still: kept,
                                            min: w.min_change_px,
                                            last_change: clock,
                                            told_still: false,
                                            owes_changed: false,
                                        },
                                    );
                                }
                            }
                        }
                    }
                }
                1 => {
                    let side = next(10) as f32;
                    let everything = next(5) == 0;
                    let areas = [rect(0.0, 0.0, side, side)];
                    let noted = if everything {
                        Changed::Everything
                    } else {
                        Changed::Areas(&areas)
                    };
                    state.note(now, (100, 100), noted);
                    if !past {
                        clock = now;
                        for m in model.values_mut() {
                            // Window 100 x 100; the change starts at its corner.
                            let px = if everything {
                                if m.rect == WatchRect::ALL {
                                    10_000.0
                                } else {
                                    100.0
                                }
                            } else if m.rect.x >= side {
                                0.0
                            } else {
                                side.min(m.rect.width) * side.min(m.rect.height)
                            };
                            if m.fires() && px >= m.min.max(1) as f32 {
                                m.last_change = now;
                                m.owes_changed = m.told_still;
                            }
                        }
                    }
                }
                op => {
                    // Either a poll at any time, or exactly when `next_due` says.
                    let due = state.next_due();
                    let now = if op == 3 { due.unwrap_or(now) } else { now };
                    if op == 3
                        && let Some(due) = due
                    {
                        let early = due - Duration::from_nanos(1);
                        if early >= clock {
                            assert_eq!(state.poll(early), [], "{at}");
                            clock = early;
                        }
                    }
                    let mut expected = Vec::new();
                    if now >= clock {
                        clock = now;
                        for (&id, m) in &mut model {
                            if m.due(clock) != Some(clock) {
                                continue;
                            }
                            let kind = if m.owes_changed { C } else { S };
                            past_due += u32::from(kind == S && m.last_change + m.still < clock);
                            (m.told_still, m.owes_changed) = (kind == S, false);
                            expected.push((id, kind));
                        }
                    }
                    let events: Vec<_> = state.poll(now).iter().map(|e| (e.id.0, e.kind)).collect();
                    assert_eq!(events, expected, "{at}");
                    if op == 3 && due.is_some() {
                        assert!(!events.is_empty(), "{at}: nothing at next_due");
                    }
                    changed += events.iter().filter(|e| e.1 == C).count();
                    still += events.iter().filter(|e| e.1 == S).count();
                }
            }
            assert_eq!(state.is_empty(), model.is_empty(), "{at}");
            let due = model.values().filter_map(|m| m.due(clock)).min();
            assert_eq!(state.next_due(), due, "{at}: next_due");
        }
    }
    assert!(
        changed > 500 && still > 2000 && past_due > 100,
        "{changed} {still} {past_due}"
    );
}

#[test]
fn random_sets_keep_the_limit() {
    let mut next = dice(7);
    let mut rig = Rig::new();
    let mut ids = std::collections::BTreeSet::new();
    let mut refused = 0;
    for _ in 0..5000 {
        let id = next(80) as u32;
        if next(5) == 0 {
            assert!(rig.set(0, id, None));
            ids.remove(&id);
        } else {
            let fits = ids.contains(&id) || ids.len() < 64;
            let side = next(3) as f32;
            assert_eq!(
                rig.set(0, id, Some(watch(rect(0.0, 0.0, side, side)))),
                fits
            );
            if fits {
                ids.insert(id);
            }
            refused += u32::from(!fits);
        }
    }
    assert!(refused > 100, "{refused}");
}
