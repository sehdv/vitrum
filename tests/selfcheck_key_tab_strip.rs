//! Keyboard operation of `GlassTabStrip`: a key must act like a click on its target.

use vitrum::KeyCode::{self, *};
use vitrum::components::{GlassTabStrip, PointerEvent, TabStripEvent, UiRect};

const KEYS: [KeyCode; 5] = [Right, Left, Home, End, Delete];
const OTHER_KEYS: [KeyCode; 12] = [
    Up,
    Down,
    Enter,
    Space,
    Escape,
    Tab,
    Backspace,
    PageUp,
    PageDown,
    Char('a'),
    Char('+'),
    Char('1'),
];
// Six tabs still fit at 90 px each inside these bounds.
const TAB_W: f32 = 90.0;
const MAX: usize = 6;

fn strip(count: usize, active: usize) -> GlassTabStrip {
    let mut s = GlassTabStrip::new(UiRect::new(10.0, 20.0, 600.0, 36.0), count, TAB_W);
    if active != 0 {
        click(&mut s, active);
        while s.step(1.0 / 60.0) {}
    }
    s
}

fn click_at(s: &mut GlassTabStrip, x: f32) -> Option<TabStripEvent> {
    s.on_pointer(PointerEvent::Down {
        x: 10.0 + x,
        y: 38.0,
    })
}

fn click(s: &mut GlassTabStrip, tab: usize) -> Option<TabStripEvent> {
    click_at(s, TAB_W * (tab as f32 + 0.5))
}

fn click_close(s: &mut GlassTabStrip, tab: usize) -> Option<TabStripEvent> {
    click_at(s, TAB_W * (tab as f32 + 1.0) - 12.0)
}

/// Applies `key` to the clicked twin and returns the event the key must give.
fn mirror(s: &mut GlassTabStrip, key: KeyCode) -> Option<TabStripEvent> {
    let (count, active) = s.state();
    let last = count - 1;
    let to = match key {
        Right => (active + 1) % count,
        Left => (active + last) % count,
        Home => 0,
        End => last,
        Delete if count > 1 => {
            assert_eq!(click_close(s, active), Some(TabStripEvent::Closed(active)));
            assert_eq!(s.state(), (last, active.min(last - 1)));
            return Some(TabStripEvent::Closed(active));
        }
        _ => return None,
    };
    if to == active {
        return None;
    }
    assert_eq!(click(s, to), Some(TabStripEvent::Selected(to)));
    Some(TabStripEvent::Selected(to))
}

fn lens(s: &GlassTabStrip) -> [f32; 5] {
    let l = s.active_lens();
    [l.x, l.y, l.width, l.height, l.corner_radius]
}

fn assert_same(keyed: &mut GlassTabStrip, clicked: &mut GlassTabStrip, case: &str) {
    assert_eq!(keyed.state(), clicked.state(), "{case}");
    for frame in 0..120 {
        assert_eq!(keyed.step(1.0 / 60.0), clicked.step(1.0 / 60.0), "{case}");
        assert_eq!(lens(keyed), lens(clicked), "{case}, frame {frame}");
    }
}

#[test]
fn every_key_matches_a_click_on_its_target() {
    for count in 1..=MAX {
        for from in 0..count {
            for key in KEYS {
                let case = format!("{key:?} from {from} of {count}");
                let (mut keyed, mut clicked) = (strip(count, from), strip(count, from));
                let want = mirror(&mut clicked, key);
                assert_eq!(keyed.on_key(key), want, "{case}");
                assert_same(&mut keyed, &mut clicked, &case);
            }
        }
    }
}

#[test]
fn a_long_sequence_while_the_lens_slides_matches_clicks() {
    let (mut keyed, mut clicked) = (strip(3, 0), strip(3, 0));
    let keys = [
        End, Left, Delete, Right, Home, Delete, Delete, Delete, Left, Enter, End,
    ];
    for (turn, key) in keys.into_iter().cycle().take(300).enumerate() {
        if turn % 5 == 0 && keyed.state().0 < MAX {
            assert_eq!(keyed.add_tab(), clicked.add_tab());
        }
        let want = mirror(&mut clicked, key);
        assert_eq!(keyed.on_key(key), want, "turn {turn}");
        for _ in 0..turn % 4 {
            keyed.step(1.0 / 60.0);
            clicked.step(1.0 / 60.0);
        }
        assert_eq!(keyed.state(), clicked.state(), "turn {turn}");
        assert_eq!(lens(&keyed), lens(&clicked), "turn {turn}");
    }
    assert_same(&mut keyed, &mut clicked, "after the sequence");
}

#[test]
fn unused_keys_and_ends_change_nothing() {
    let idle = OTHER_KEYS
        .iter()
        .map(|&key| (3, 1, key))
        .chain([(3, 0, Home), (3, 2, End)])
        .chain(KEYS.map(|key| (1, 0, key)))
        .chain(KEYS.map(|key| (0, 0, key)));
    for (count, from, key) in idle {
        let case = format!("{key:?} from {from} of {count}");
        let mut s = strip(count, from);
        let before = (s.state(), lens(&s));
        assert_eq!(s.on_key(key), None, "{case}");
        assert!(!s.step(1.0 / 60.0), "{case}");
        assert_eq!((s.state(), lens(&s)), before, "{case}");
    }
}

#[test]
fn degenerate_sizes_never_panic() {
    for size in [0.0, -5.0, f32::NAN, f32::INFINITY, f32::MAX] {
        let mut s = GlassTabStrip::new(UiRect::new(size, size, size, size), 3, size);
        assert_eq!(s.on_key(Left), Some(TabStripEvent::Selected(2)), "{size}");
        for left in [2, 1] {
            assert_eq!(
                s.on_key(Delete),
                Some(TabStripEvent::Closed(left)),
                "{size}"
            );
            s.step(1.0 / 60.0);
        }
        assert_eq!(s.on_key(Delete), None, "{size}");
        assert_eq!(s.state(), (1, 0), "{size}");
    }
}

#[test]
fn random_keys_over_many_shapes_follow_the_model() {
    let mut seed = 0x2545_f491_4f6c_dd1d_u64;
    let mut rand = move |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % n as u64) as usize
    };
    let all: Vec<KeyCode> = KEYS.into_iter().chain(OTHER_KEYS).collect();
    let mut cases = 0;
    for width in [1.0, 90.0, 320.0, 4000.0_f32] {
        for height in [8.0, 36.0, 90.0_f32] {
            for start in [1, 2, 9, 200] {
                let bounds = UiRect::new(-30.0, 7.0, width, height);
                let mut s = GlassTabStrip::new(bounds, start, 160.0);
                let (mut count, mut active) = (start, 0);
                for turn in 0..400 {
                    let case = format!("{width}x{height}, start {start}, turn {turn}");
                    if rand(7) == 0 {
                        assert_eq!(s.add_tab(), count, "{case}");
                        (count, active) = (count + 1, count);
                    }
                    // Half the turns use a key the strip reacts to.
                    let key = if rand(2) == 0 {
                        KEYS[rand(5)]
                    } else {
                        all[rand(all.len())]
                    };
                    let mut want = None;
                    let to = match key {
                        Right => (active + 1) % count,
                        Left => (active + count - 1) % count,
                        Home => 0,
                        End => count - 1,
                        _ => active,
                    };
                    if key == Delete && count > 1 {
                        want = Some(TabStripEvent::Closed(active));
                        count -= 1;
                        active = active.min(count - 1);
                    } else if to != active {
                        want = Some(TabStripEvent::Selected(to));
                        active = to;
                    }
                    while s.step(1.0 / 60.0) {}
                    let before = lens(&s);
                    assert_eq!(s.on_key(key), want, "{case}, {key:?}");
                    assert_eq!(s.state(), (count, active), "{case}, {key:?}");
                    let moved = s.step(1.0 / 60.0);
                    if want.is_none() {
                        assert!(!moved && lens(&s) == before, "{case}, {key:?}");
                    }
                    while s.step(1.0 / 60.0) {}
                    // The layout rule of the strip, which keys must not change.
                    let add = height.clamp(24.0, 40.0);
                    let w = ((width - add - 8.0).max(40.0) / count as f32).min(160.0);
                    let x = -30.0 + w * active as f32 + 2.0;
                    assert!((lens(&s)[0] - x).abs() < 1.0, "{case}, {key:?}");
                    cases += 1;
                }
            }
        }
    }
    assert_eq!(cases, 4 * 3 * 4 * 400);
}
