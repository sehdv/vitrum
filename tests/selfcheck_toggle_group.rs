//! `GlassToggleGroup`: any number of options on, one glass piece per run of neighbours.

use vitrum::KeyCode;
use vitrum::LensSpec;
use vitrum::components::{GlassToggleGroup, PointerEvent, UiRect};

const CELL: f32 = 40.0;
const HEIGHT: f32 = 32.0;
const LEFT: f32 = 10.0;
const TOP: f32 = 5.0;

fn group(count: usize) -> GlassToggleGroup {
    GlassToggleGroup::new(UiRect::new(LEFT, TOP, CELL * count as f32, HEIGHT), count)
}

fn centre(i: usize) -> (f32, f32) {
    (LEFT + CELL * (i as f32 + 0.5), TOP + 0.5 * HEIGHT)
}

fn down(g: &mut GlassToggleGroup, (x, y): (f32, f32)) -> Option<usize> {
    g.on_pointer(PointerEvent::Down { x, y })
}

fn up(g: &mut GlassToggleGroup, (x, y): (f32, f32)) -> Option<usize> {
    g.on_pointer(PointerEvent::Up { x, y })
}

fn on(g: &GlassToggleGroup, count: usize) -> u32 {
    (0..count).fold(0, |bits, i| bits | (u32::from(g.is_on(i)) << i))
}

fn settle(g: &mut GlassToggleGroup) {
    for _ in 0..2000 {
        if !g.step(1.0 / 120.0) {
            return;
        }
    }
    panic!("never settled: {g:?}");
}

/// How opaque the glass is at `x`. The shader lays each lens over the ones before.
fn glass(lenses: &[LensSpec], x: f32) -> f32 {
    1.0 - lenses
        .iter()
        .filter(|l| x >= l.x && x <= l.x + l.width)
        .fold(1.0, |clear, l| clear * (1.0 - l.opacity))
}

/// Steps up to `frames` times; the options in `stays` keep their glass throughout.
fn watch(g: &mut GlassToggleGroup, frames: usize, stays: u32, case: &str) {
    for frame in 0..=frames {
        let lenses = g.lenses();
        for i in (0..16).filter(|i| stays & (1 << i) != 0) {
            let seen = glass(&lenses, centre(i).0);
            assert!(seen > 0.99, "{case} frame {frame} option {i}: {seen}");
        }
        if frame == frames || !g.step(1.0 / 120.0) {
            break;
        }
    }
}

#[test]
fn an_option_that_stays_on_never_blinks() {
    const N: usize = 6;
    let mut cases = 0;
    for bits in 0..1_u32 << N {
        let mut start = group(N);
        (0..N).for_each(|i| start.set_on(i, bits & (1 << i) != 0));
        settle(&mut start);
        for (a, b) in (0..N).flat_map(|a| (0..N).map(move |b| (a, b))) {
            for gap in [0, 1, 8, 24, 600] {
                let case = format!("bits {bits:06b}, {a} then {b} after {gap}");
                let mut g = start.clone();
                let first = bits ^ (1 << a);
                let second = first ^ (1 << b);
                g.set_on(a, first & (1 << a) != 0);
                watch(&mut g, gap, bits & first, &case);
                g.set_on(b, second & (1 << b) != 0);
                watch(&mut g, 2000, bits & first & second, &case);
                settle(&mut g);
                assert_runs(&g, second, N);
                cases += 1;
            }
        }
    }
    assert_eq!(cases, 64 * 36 * 5);
}

#[test]
fn a_run_that_is_not_touched_does_not_change() {
    const N: usize = 8;
    for bits in 0..1_u32 << N {
        let mut start = group(N);
        (0..N).for_each(|i| start.set_on(i, bits & (1 << i) != 0));
        settle(&mut start);
        for k in 0..N {
            // Runs that neither hold `k` nor border it.
            let far: Vec<_> = start
                .lenses()
                .into_iter()
                .filter(|l| {
                    let cell = LEFT + CELL * k as f32;
                    l.x + l.width < cell - 1.0 || l.x > cell + CELL + 1.0
                })
                .collect();
            let mut g = start.clone();
            g.set_on(k, !g.is_on(k));
            loop {
                let lenses = g.lenses();
                assert!(far.iter().all(|l| lenses.contains(l)), "{bits:b} {k}");
                if !g.step(1.0 / 120.0) {
                    break;
                }
            }
        }
    }
}

/// `(left, right)` of each run of on options, from the bit pattern.
fn runs(bits: u32, count: usize) -> Vec<(f32, f32)> {
    let is = |i: usize| i < count && bits & (1 << i) != 0;
    (0..count)
        .filter(|&i| is(i) && (i == 0 || !is(i - 1)))
        .map(|a| {
            let b = (a..).find(|&i| !is(i)).unwrap();
            (LEFT + CELL * a as f32, LEFT + CELL * b as f32)
        })
        .collect()
}

fn assert_runs(g: &GlassToggleGroup, bits: u32, count: usize) {
    let mut lenses = g.lenses();
    lenses.sort_by(|a, b| a.x.total_cmp(&b.x));
    let want = runs(bits, count);
    assert_eq!(lenses.len(), want.len(), "bits {bits:b}: {lenses:?}");
    for (lens, (left, right)) in lenses.iter().zip(want) {
        assert!((lens.x - left).abs() < 0.05, "bits {bits:b}: {lenses:?}");
        assert!(
            (lens.x + lens.width - right).abs() < 0.05,
            "bits {bits:b}: {lenses:?}"
        );
        assert_eq!((lens.y, lens.height), (TOP, HEIGHT));
        assert!(lens.opacity > 0.99, "bits {bits:b}: {lenses:?}");
    }
}

#[test]
fn new_clamps_the_count_and_ignores_options_out_of_range() {
    for (asked, count) in [(0, 1), (1, 1), (3, 3), (16, 16), (17, 16), (usize::MAX, 16)] {
        let mut g = GlassToggleGroup::new(UiRect::new(0.0, 0.0, 320.0, 32.0), asked);
        assert_eq!(g.focused(), 0);
        assert!(g.lenses().is_empty());
        assert!(!g.step(1.0 / 60.0));
        for i in [count, count + 1, usize::MAX] {
            g.set_on(i, true);
            assert!(!g.is_on(i));
        }
        assert!(g.lenses().is_empty(), "count {asked}");
        for i in 0..count {
            assert!(!g.is_on(i));
            g.set_on(i, true);
            assert!(g.is_on(i));
        }
        settle(&mut g);
        assert_eq!(g.lenses().len(), 1);
        g.on_key(KeyCode::End);
        assert_eq!(g.focused(), count - 1);
    }
}

#[test]
fn a_click_needs_down_and_up_on_the_same_option() {
    let outside = [
        (LEFT - 1.0, TOP + 16.0),
        (LEFT + 4.0 * CELL + 1.0, TOP + 16.0),
        (LEFT + 60.0, TOP - 1.0),
        (LEFT + 0.5, TOP + 0.5),
        (f32::NAN, TOP + 16.0),
        (LEFT + 60.0, f32::INFINITY),
    ];
    let points: Vec<_> = (0..4).map(centre).chain(outside).collect();
    for (a, &from) in points.iter().enumerate() {
        for (b, &to) in points.iter().enumerate() {
            let mut g = group(4);
            assert_eq!(down(&mut g, from), None);
            let want = (a == b && a < 4).then_some(a);
            assert_eq!(up(&mut g, to), want, "{from:?} -> {to:?}");
            assert_eq!(on(&g, 4), want.map_or(0, |i| 1 << i));
            assert_eq!(g.focused(), want.unwrap_or(0));
            assert_eq!(up(&mut g, to), None, "second up");
        }
    }
    let mut g = group(4);
    assert_eq!(up(&mut g, centre(1)), None);
    down(&mut g, centre(1));
    g.on_pointer(PointerEvent::Leave);
    assert_eq!(up(&mut g, centre(1)), None);
    down(&mut g, centre(1));
    down(&mut g, outside[0]);
    assert_eq!(up(&mut g, centre(1)), None);
    assert_eq!(on(&g, 4), 0);
    // A move in between does not cancel, and a second click switches off again.
    for want in [0b10, 0] {
        down(&mut g, centre(1));
        let (x, y) = centre(2);
        assert_eq!(g.on_pointer(PointerEvent::Move { x, y }), None);
        assert_eq!(up(&mut g, centre(1)), Some(1));
        assert_eq!(on(&g, 4), want);
    }
}

#[test]
fn keys_follow_a_plain_model() {
    const KEYS: [KeyCode; 17] = [
        KeyCode::Left,
        KeyCode::Right,
        KeyCode::Home,
        KeyCode::End,
        KeyCode::Space,
        KeyCode::Enter,
        KeyCode::Up,
        KeyCode::Down,
        KeyCode::Escape,
        KeyCode::Tab,
        KeyCode::Char(' '),
        KeyCode::Char('a'),
        KeyCode::Backspace,
        KeyCode::Delete,
        KeyCode::PageUp,
        KeyCode::PageDown,
        KeyCode::Right,
    ];
    for count in [1, 2, 5, 16] {
        let mut g = group(count);
        let (mut focus, mut bits, mut seed) = (0, 0_u32, 7_u32);
        for _ in 0..3000 {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            let key = KEYS[(seed >> 16) as usize % KEYS.len()];
            let mut want = None;
            match key {
                KeyCode::Left => focus = focus.max(1) - 1,
                KeyCode::Right => focus = (focus + 1).min(count - 1),
                KeyCode::Home => focus = 0,
                KeyCode::End => focus = count - 1,
                KeyCode::Space | KeyCode::Enter => {
                    bits ^= 1 << focus;
                    want = Some(focus);
                }
                _ => {}
            }
            assert_eq!(g.on_key(key), want, "{key:?}");
            assert_eq!((g.focused(), on(&g, count)), (focus, bits), "{key:?}");
        }
        settle(&mut g);
        assert_runs(&g, bits, count);
    }
}

#[test]
fn settled_lenses_are_one_per_run_whatever_the_order() {
    const N: usize = 6;
    for bits in 0..1_u32 << N {
        let wanted = |i: &usize| bits & (1 << i) != 0;
        let orders: [Vec<usize>; 3] = [
            (0..N).collect(),
            (0..N).rev().collect(),
            vec![3, 0, 5, 2, 4, 1],
        ];
        for order in orders {
            // One at a time, settled or not between switches, and from all on.
            for (frames, start_full) in [(0, false), (3, false), (500, false), (500, true)] {
                let mut g = group(N);
                if start_full {
                    (0..N).for_each(|i| g.set_on(i, true));
                    settle(&mut g);
                }
                for &i in &order {
                    g.set_on(i, wanted(&i));
                    for _ in 0..frames {
                        g.step(1.0 / 120.0);
                    }
                }
                settle(&mut g);
                assert_runs(&g, bits, N);
            }
        }
    }
}

#[test]
fn a_lone_option_appears_and_disappears_in_place() {
    let mut g = group(5);
    for i in [0, 4, 2] {
        // Leave the option's own springs somewhere wide first.
        (0..5).for_each(|j| g.set_on(j, true));
        settle(&mut g);
        (0..5).for_each(|j| g.set_on(j, false));
        settle(&mut g);
        assert!(g.lenses().is_empty());
        for switch_on in [true, false] {
            g.set_on(i, switch_on);
            let mut last = if switch_on { 0.0 } else { 1.0 };
            while g.step(1.0 / 120.0) {
                for lens in g.lenses() {
                    assert_eq!((lens.x, lens.width), (LEFT + CELL * i as f32, CELL));
                    assert!(if switch_on {
                        lens.opacity >= last
                    } else {
                        lens.opacity <= last
                    });
                    last = lens.opacity;
                }
            }
        }
        assert!(g.lenses().is_empty());
    }
}

/// How much of the glass covers `x`: the strongest lens there.
fn cover(lenses: &[LensSpec], x: f32) -> f32 {
    lenses
        .iter()
        .filter(|l| x >= l.x && x <= l.x + l.width)
        .fold(0.0, |most, l| most.max(l.opacity))
}

#[test]
fn nothing_jumps_while_runs_join_and_split() {
    const N: usize = 8;
    let dt = 1.0 / 240.0;
    let mut g = group(N);
    let (mut seed, mut before) = (3_u32, Vec::new());
    for frame in 0..20_000 {
        if frame % 7 == 0 {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            let i = (seed >> 16) as usize % N;
            g.set_on(i, !g.is_on(i));
        }
        let moving = g.step(dt);
        let lenses = g.lenses();
        assert!(lenses.len() <= N);
        for l in &lenses {
            assert!(
                l.x.is_finite() && l.width.is_finite() && l.width >= 1.0,
                "{l:?}"
            );
            assert!((0.0..=1.0).contains(&l.opacity), "{l:?}");
        }
        // Sampled across the group, coverage changes only gradually except
        // where an edge is passing by.
        let now: Vec<f32> = (0..N).map(|i| cover(&lenses, centre(i).0)).collect();
        if !before.is_empty() {
            for (i, (a, b)) in before.iter().zip(&now).enumerate() {
                let edge = lenses.iter().any(|l| {
                    (l.x - centre(i).0).abs() < 12.0 || (l.x + l.width - centre(i).0).abs() < 12.0
                });
                assert!(
                    edge || (a - b).abs() < 0.15,
                    "frame {frame} cell {i}: {a} -> {b}"
                );
            }
        }
        before = now;
        assert!(moving || lenses.len() <= N);
    }
}

#[test]
fn joining_and_splitting_move_edges_without_a_fade() {
    // Extend right, extend left, shrink: the piece keeps its opacity and one edge slides.
    for (first, then, switch_on) in [(0, 1, true), (1, 0, true)] {
        let mut g = group(3);
        g.set_on(first, true);
        settle(&mut g);
        g.set_on(then, switch_on);
        let mut previous = g.lenses();
        while g.step(1.0 / 240.0) {
            let lenses = g.lenses();
            assert_eq!(lenses.len(), 1, "{lenses:?}");
            assert_eq!(lenses[0].opacity, 1.0);
            assert!((lenses[0].x - previous[0].x).abs() < 4.0);
            assert!((lenses[0].width - previous[0].width).abs() < 4.0);
            previous = lenses;
        }
        assert_runs(&g, 0b11, 3);
    }
}

#[test]
fn step_reports_motion_then_holds_still() {
    let mut g = group(3);
    g.set_on(0, true);
    g.set_on(2, true);
    for dt in [0.0, -1.0, f32::NAN] {
        assert!(g.step(dt));
    }
    settle(&mut g);
    g.set_on(1, true);
    assert!(g.step(1.0 / 60.0));
    settle(&mut g);
    let still = g.lenses();
    assert!(!g.step(1.0 / 60.0));
    g.set_on(1, true);
    assert!(!g.step(1.0 / 60.0));
    assert_eq!(g.lenses(), still);
}

#[test]
fn zero_size_bounds_stay_finite_and_unclickable() {
    let mut g = GlassToggleGroup::new(UiRect::new(f32::NAN, 0.0, 0.0, -4.0), 3);
    assert_eq!(down(&mut g, (0.0, 0.0)), None);
    assert_eq!(up(&mut g, (0.0, 0.0)), None);
    g.set_on(1, true);
    settle(&mut g);
    let lens = g.lenses()[0];
    assert_eq!((lens.x, lens.width, lens.height), (0.0, 1.0, 1.0));
}
