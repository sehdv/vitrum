//! Behaviour of `FocusManager`: Tab order, arrow movement, traps, pointer and ring.

use vitrum::components::{PointerEvent, UiRect};
use vitrum::{FocusId, FocusManager, KeyCode, LensSpec, Modifiers};

const SHIFT: Modifiers = Modifiers {
    shift: true,
    ..Modifiers::NONE
};
const ARROWS: [KeyCode; 4] = [KeyCode::Up, KeyCode::Down, KeyCode::Left, KeyCode::Right];

/// Offsets of elements, and the one that must be reached.
type Case<'a> = (&'a [(f32, f32)], Option<FocusId>);
/// A direction, and how a layout is turned towards it.
type Turn = (KeyCode, fn(f32, f32) -> (f32, f32));

/// A 20 x 20 element centred on `(x, y)`.
fn at(x: f32, y: f32) -> UiRect {
    UiRect::new(x - 10.0, y - 10.0, 20.0, 20.0)
}

/// Elements `1..=n` in a row, 100 px apart.
fn row(n: u32) -> FocusManager {
    let mut m = FocusManager::new();
    for id in 1..=n {
        m.register(id, at(100.0 * id as f32, 100.0), 4.0);
    }
    m
}

fn tab(m: &mut FocusManager) -> Option<FocusId> {
    m.on_key(Modifiers::NONE, KeyCode::Tab)
}

fn back(m: &mut FocusManager) -> Option<FocusId> {
    m.on_key(SHIFT, KeyCode::Tab)
}

fn down(m: &mut FocusManager, x: f32, y: f32) -> Option<FocusId> {
    m.on_pointer(PointerEvent::Down { x, y })
}

fn settle(m: &mut FocusManager) {
    for _ in 0..600 {
        m.step(1.0 / 60.0);
    }
}

fn lens(m: &FocusManager) -> LensSpec {
    m.ring_lens().expect("ring visible")
}

#[test]
fn tab_walks_registration_order_and_wraps() {
    let mut empty = FocusManager::new();
    assert_eq!((tab(&mut empty), back(&mut empty)), (None, None));

    let mut one = row(1);
    assert_eq!([tab(&mut one), tab(&mut one), back(&mut one)], [Some(1); 3]);

    let mut m = row(3);
    let forward: Vec<_> = (0..4).map(|_| tab(&mut m)).collect();
    assert_eq!(forward, [Some(1), Some(2), Some(3), Some(1)]);
    assert_eq!([back(&mut m), back(&mut m)], [Some(3), Some(2)]);
    m.blur();
    assert_eq!(back(&mut m), Some(3));

    // Updating an element keeps its place; a re-registered one goes to the end.
    m.register(1, at(900.0, 900.0), 0.0);
    m.blur();
    assert_eq!([tab(&mut m), tab(&mut m)], [Some(1), Some(2)]);
    m.unregister(1);
    m.register(1, at(100.0, 100.0), 0.0);
    m.blur();
    assert_eq!([tab(&mut m), back(&mut m)], [Some(2), Some(1)]);
}

#[test]
fn other_keys_and_modified_tab_are_not_used() {
    let mut m = row(3);
    m.focus(2);
    let modified = [
        Modifiers::CTRL,
        Modifiers::CTRL_SHIFT,
        Modifiers {
            alt: true,
            ..Modifiers::NONE
        },
        Modifiers {
            meta: true,
            ..SHIFT
        },
    ];
    for modifiers in modified {
        assert_eq!(m.on_key(modifiers, KeyCode::Tab), None);
    }
    for key in ARROWS
        .into_iter()
        .chain([KeyCode::Enter, KeyCode::Space, KeyCode::Escape])
    {
        assert_eq!(m.on_key(Modifiers::NONE, key), None);
    }
    for key in [KeyCode::Enter, KeyCode::Space, KeyCode::Char('a')] {
        assert_eq!(m.move_towards(key), None);
    }
    assert_eq!(m.focused(), Some(2));
    settle(&mut m);
    assert!(m.ring_lens().is_none(), "unused keys do not show the ring");
}

#[test]
fn tab_continues_at_the_place_of_an_unregistered_focus() {
    // (focused, removed afterwards, Tab result, Shift+Tab result) out of 1..=5
    let cases: [(FocusId, &[FocusId], FocusId, FocusId); 6] = [
        (3, &[], 4, 2),
        (3, &[1], 4, 2),
        (3, &[4], 5, 2),
        (3, &[2], 4, 1),
        (5, &[], 1, 4),
        (1, &[], 2, 5),
    ];
    for (focused, removed, forward, backward) in cases {
        for (shift, expected) in [(false, forward), (true, backward)] {
            let mut m = row(5);
            m.focus(focused);
            m.unregister(focused);
            assert_eq!(m.focused(), None);
            for &id in removed {
                m.unregister(id);
            }
            m.unregister(99);
            let got = if shift { back(&mut m) } else { tab(&mut m) };
            assert_eq!(got, Some(expected), "{focused} {removed:?} {shift}");
        }
    }
    // Removing the only element leaves nothing to go to, in both directions.
    let mut m = row(1);
    m.focus(1);
    m.unregister(1);
    assert_eq!((back(&mut m), tab(&mut m)), (None, None));
    // blur and an outside press forget the place.
    for forget in [FocusManager::blur, |m: &mut FocusManager| {
        down(m, -500.0, -500.0);
    }] {
        let mut m = row(5);
        m.focus(3);
        m.unregister(3);
        forget(&mut m);
        assert_eq!(tab(&mut m), Some(1));
    }
}

#[test]
fn arrows_move_to_the_nearest_element_in_the_cone() {
    // Offsets of elements 2.. from element 1, and the expected target of Right.
    let cases: [Case; 9] = [
        (&[(100.0, 0.0), (50.0, 0.0)], Some(3)),
        (&[(50.0, 50.0)], Some(2)),
        (&[(50.0, 51.0)], None),
        (&[(-50.0, 0.0)], None),
        (&[(0.0, 0.0)], None),
        // 40 + 2 * 30 = 100 loses against 90.
        (&[(40.0, 30.0), (90.0, 0.0)], Some(3)),
        (&[(40.0, -20.0), (90.0, 0.0)], Some(2)),
        (&[(60.0, 20.0), (60.0, -20.0)], Some(2)),
        (&[(100.0, 0.0), (100.0, 0.0)], Some(2)),
    ];
    // Right, then the same layout turned towards each other direction.
    let turns: [Turn; 4] = [
        (KeyCode::Right, |x, y| (x, y)),
        (KeyCode::Left, |x, y| (-x, y)),
        (KeyCode::Down, |x, y| (y, x)),
        (KeyCode::Up, |x, y| (y, -x)),
    ];
    for (key, turn) in turns {
        for (offsets, expected) in cases {
            let mut m = FocusManager::new();
            m.register(1, at(500.0, 500.0), 0.0);
            for (i, &(x, y)) in offsets.iter().enumerate() {
                let (x, y) = turn(x, y);
                m.register(i as u32 + 2, at(500.0 + x, 500.0 + y), 0.0);
            }
            m.focus(1);
            assert_eq!(m.move_towards(key), expected, "{key:?} {offsets:?}");
            assert_eq!(m.focused(), expected.or(Some(1)));
        }
    }
}

#[test]
fn an_arrow_without_focus_acts_like_tab() {
    for key in ARROWS {
        assert_eq!(FocusManager::new().move_towards(key), None);
        let mut m = row(3);
        assert_eq!(m.move_towards(key), Some(1), "{key:?}");
        settle(&mut m);
        assert!(m.ring_lens().is_some());
    }
}

#[test]
fn a_trap_keeps_every_route_on_its_members() {
    let mut m = row(5);
    m.pop_trap();
    m.focus(5);
    // Slice order does not matter: the first member in Tab order gets the focus.
    m.push_trap(&[3, 2, 9]);
    assert_eq!(m.focused(), Some(2));
    assert_eq!(
        [tab(&mut m), tab(&mut m), back(&mut m)],
        [Some(3), Some(2), Some(3)]
    );
    assert!(!m.focus(4));
    assert_eq!(m.move_towards(KeyCode::Right), None);
    assert_eq!(down(&mut m, 400.0, 100.0), None);
    assert_eq!(down(&mut m, -500.0, -500.0), None);
    assert_eq!(m.focused(), Some(3));
    assert_eq!(down(&mut m, 200.0, 100.0), Some(2));

    // A member registered later joins in.
    m.register(9, at(900.0, 100.0), 0.0);
    assert_eq!([back(&mut m), tab(&mut m)], [Some(9), Some(2)]);

    // Nested: only the inner members; popping restores the focus from before.
    m.push_trap(&[4]);
    assert_eq!([m.focused(), tab(&mut m)], [Some(4); 2]);
    assert!(!m.focus(2));
    m.pop_trap();
    assert_eq!(m.focused(), Some(2));
    assert!(!m.focus(4));
    m.pop_trap();
    assert_eq!(m.focused(), Some(5));
    assert!(m.focus(4));
}

#[test]
fn a_trap_without_members_or_earlier_element_leaves_no_focus() {
    let mut m = row(3);
    m.focus(1);
    m.push_trap(&[7]);
    assert_eq!(m.focused(), None);
    assert_eq!((tab(&mut m), m.move_towards(KeyCode::Left)), (None, None));
    m.register(7, at(700.0, 100.0), 0.0);
    assert_eq!(tab(&mut m), Some(7));
    m.unregister(1);
    m.pop_trap();
    assert_eq!(m.focused(), None);
    assert_eq!(tab(&mut m), Some(2));
}

#[test]
fn a_press_focuses_the_topmost_element_under_the_point() {
    let mut m = FocusManager::new();
    m.register(1, UiRect::new(0.0, 0.0, 100.0, 40.0), 20.0);
    m.register(2, UiRect::new(50.0, 0.0, 100.0, 40.0), 0.0);
    assert_eq!(down(&mut m, 75.0, 20.0), Some(2));
    assert_eq!(down(&mut m, 25.0, 20.0), Some(1));
    for event in [
        PointerEvent::Move { x: 75.0, y: 20.0 },
        PointerEvent::Up { x: 75.0, y: 20.0 },
        PointerEvent::Up { x: -9.0, y: -9.0 },
        PointerEvent::Leave,
    ] {
        assert_eq!(m.on_pointer(event), None);
        assert_eq!(m.focused(), Some(1));
    }
    // The rounded corner of element 1 and a NaN point are outside.
    for (x, y) in [(1.0, 1.0), (f32::NAN, 20.0)] {
        m.focus(1);
        assert_eq!(down(&mut m, x, y), None);
        assert_eq!(m.focused(), None);
    }
    // In a trap, a non-member on top does not shadow a member.
    m.push_trap(&[1]);
    assert_eq!(down(&mut m, 75.0, 20.0), Some(1));
}

#[test]
fn the_ring_surrounds_the_element_and_only_keys_show_it() {
    let mut m = row(3);
    assert!(m.focus(1));
    assert!(!m.focus(8));
    settle(&mut m);
    assert!(m.ring_lens().is_none());

    tab(&mut m);
    assert!(m.step(1.0 / 60.0));
    let ring = lens(&m);
    // Appearing: already at element 2, while still fading in.
    assert_eq!(
        (ring.x, ring.y, ring.width, ring.height),
        (187.0, 87.0, 26.0, 26.0)
    );
    assert!(ring.opacity > 0.0 && ring.opacity < 1.0);
    settle(&mut m);
    assert!(!m.step(1.0 / 60.0));
    let ring = lens(&m);
    assert_eq!((ring.corner_radius, ring.opacity), (7.0, 1.0));
    assert_eq!((ring.refraction_boost, ring.rim_boost), (1.6, 2.0));
    assert_eq!(ring.tint_rgba, [0.0; 4]);

    // A visible ring glides, and follows new bounds; focus() keeps it visible.
    for (change, target) in [
        (
            (|m: &mut FocusManager| {
                m.focus(3);
            }) as fn(&mut FocusManager),
            287.0,
        ),
        (|m| m.register(3, at(500.0, 100.0), 4.0), 487.0),
    ] {
        let from = lens(&m).x;
        change(&mut m);
        m.step(1.0 / 60.0);
        let x = lens(&m).x;
        assert!(x > from && x < target, "{from} {x} {target}");
        settle(&mut m);
        assert_eq!(lens(&m).x, target);
    }

    // blur fades it out, focus() brings it back at the new element without a glide.
    m.blur();
    m.step(1.0 / 60.0);
    assert!(lens(&m).opacity < 1.0);
    settle(&mut m);
    assert!(m.ring_lens().is_none());
    m.focus(1);
    m.step(1.0 / 60.0);
    assert_eq!(lens(&m).x, 87.0);
}

#[test]
fn a_press_or_losing_the_element_hides_the_ring() {
    let changes: [fn(&mut FocusManager); 4] = [
        |m| {
            down(m, 200.0, 100.0);
        },
        |m| {
            down(m, -500.0, -500.0);
        },
        |m| m.unregister(1),
        |m| m.push_trap(&[9]),
    ];
    for change in changes {
        let mut m = row(3);
        tab(&mut m);
        settle(&mut m);
        change(&mut m);
        settle(&mut m);
        assert!(m.ring_lens().is_none());
    }
    // After a press, focus() does not show the ring; nor does a press beside the members of a trap leave it.
    let mut m = row(3);
    tab(&mut m);
    down(&mut m, 200.0, 100.0);
    m.focus(3);
    settle(&mut m);
    assert!(m.ring_lens().is_none());
    // An arrow with no candidate does not reveal it.
    assert_eq!(m.move_towards(KeyCode::Right), None);
    settle(&mut m);
    assert!(m.ring_lens().is_none());
    m.push_trap(&[1]);
    tab(&mut m);
    settle(&mut m);
    assert!(m.ring_lens().is_some());
    down(&mut m, 300.0, 100.0);
    settle(&mut m);
    assert!(m.ring_lens().is_none());
    assert_eq!(m.focused(), Some(1));
}

/// The same rules written another way: an unregistered focused element stays in the list
/// as a ghost, which is where Tab goes on from.
#[derive(Default)]
struct Model {
    /// `(id, x, y, ghost)` in Tab order.
    list: Vec<(FocusId, f32, f32, bool)>,
    focused: Option<FocusId>,
    traps: Vec<(Vec<FocusId>, Option<FocusId>)>,
    shown: bool,
}

impl Model {
    fn find(&self, id: FocusId) -> Option<usize> {
        self.list.iter().position(|e| e.0 == id && !e.3)
    }

    fn allowed(&self, i: usize) -> bool {
        let e = self.list[i];
        !e.3 && self.traps.last().is_none_or(|t| t.0.contains(&e.0))
    }

    fn set(&mut self, id: Option<FocusId>) {
        self.list.retain(|e| !e.3);
        self.focused = id;
    }

    fn register(&mut self, id: FocusId, x: f32, y: f32) {
        match self.find(id) {
            Some(i) => self.list[i] = (id, x, y, false),
            None => self.list.push((id, x, y, false)),
        }
    }

    fn unregister(&mut self, id: FocusId) {
        let Some(i) = self.find(id) else { return };
        if self.focused == Some(id) {
            self.focused = None;
            self.list[i].3 = true;
        } else {
            self.list.remove(i);
        }
    }

    fn tab(&mut self, backwards: bool) -> Option<FocusId> {
        let n = self.list.len();
        let cursor = self
            .focused
            .and_then(|id| self.find(id))
            .or_else(|| self.list.iter().position(|e| e.3));
        let order: Vec<usize> = match (cursor, backwards) {
            (Some(c), false) => (1..=n).map(|k| (c + k) % n).collect(),
            (Some(c), true) => (1..=n).map(|k| (c + n - k) % n).collect(),
            (None, false) => (0..n).collect(),
            (None, true) => (0..n).rev().collect(),
        };
        let id = self.list[order.into_iter().find(|&i| self.allowed(i))?].0;
        self.shown = true;
        self.set(Some(id));
        Some(id)
    }

    fn arrow(&mut self, key: KeyCode) -> Option<FocusId> {
        let Some(c) = self.focused.and_then(|id| self.find(id)) else {
            return self.tab(false);
        };
        let (_, fx, fy, _) = self.list[c];
        let mut best: Option<(f32, FocusId)> = None;
        for i in (0..self.list.len()).filter(|&i| self.allowed(i)) {
            let (id, x, y, _) = self.list[i];
            let (dx, dy) = (x - fx, y - fy);
            let (along, side) = match key {
                KeyCode::Up => (-dy, dx.abs()),
                KeyCode::Down => (dy, dx.abs()),
                KeyCode::Left => (-dx, dy.abs()),
                _ => (dx, dy.abs()),
            };
            let score = along + 2.0 * side;
            if along > 0.0 && side <= along && best.is_none_or(|b| score < b.0) {
                best = Some((score, id));
            }
        }
        let id = best?.1;
        self.shown = true;
        self.set(Some(id));
        Some(id)
    }

    fn press(&mut self, px: f32, py: f32) -> Option<FocusId> {
        let hit = (0..self.list.len())
            .rev()
            .filter(|&i| self.allowed(i))
            .map(|i| self.list[i])
            .find(|e| (px - e.1).abs() <= 10.0 && (py - e.2).abs() <= 10.0)
            .map(|e| e.0);
        self.shown = false;
        if hit.is_some() || self.traps.is_empty() {
            self.set(hit);
        }
        hit
    }

    /// Where the ring belongs: the corner of the focused element, 3 px out.
    fn ring(&self) -> Option<(f32, f32)> {
        let i = self.find(self.focused.filter(|_| self.shown)?)?;
        Some((self.list[i].1 - 13.0, self.list[i].2 - 13.0))
    }
}

#[test]
fn random_histories_match_the_rules() {
    let mut seed = 0x2545_f491_4f6c_dd1d_u64;
    let mut roll = move |n: u64| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed % n
    };
    let (mut appearances, mut settled) = (0, 0);
    for run in 0..3000 {
        let mut m = FocusManager::new();
        let mut model = Model::default();
        let mut history = Vec::new();
        for _ in 0..60 {
            let invisible = m.ring_lens().is_none();
            let id = roll(6) as u32 + 1;
            // A coarse grid gives equal centres, ties, 45 degree edges and overlaps.
            let (x, y) = (roll(7) as f32 * 15.0, roll(7) as f32 * 15.0);
            let op = roll(12);
            history.push((op, id, x, y));
            let context = |h: &[(u64, u32, f32, f32)]| format!("run {run}: {h:?}");
            match op {
                0 | 1 => {
                    m.register(id, at(x, y), 0.0);
                    model.register(id, x, y);
                }
                2 => {
                    // Removing the focused element is the interesting case.
                    let id = model.focused.filter(|_| x < 45.0).unwrap_or(id);
                    m.unregister(id);
                    model.unregister(id);
                }
                3 => {
                    let ok = model.find(id).is_some_and(|i| model.allowed(i));
                    assert_eq!(m.focus(id), ok, "{}", context(&history));
                    if ok {
                        model.set(Some(id));
                    }
                }
                4 => {
                    m.blur();
                    model.set(None);
                }
                5 => assert_eq!(tab(&mut m), model.tab(false), "{}", context(&history)),
                6 => assert_eq!(back(&mut m), model.tab(true), "{}", context(&history)),
                7 | 8 => {
                    let key = ARROWS[roll(4) as usize];
                    assert_eq!(
                        m.move_towards(key),
                        model.arrow(key),
                        "{key:?} {}",
                        context(&history)
                    );
                }
                9 => assert_eq!(
                    down(&mut m, x, y),
                    model.press(x, y),
                    "{}",
                    context(&history)
                ),
                10 => {
                    let bits = roll(64);
                    let members: Vec<u32> = (1..=6).filter(|i| bits >> (i - 1) & 1 == 1).collect();
                    m.push_trap(&members);
                    model.traps.push((members, model.focused));
                    let first = (0..model.list.len()).find(|&i| model.allowed(i));
                    let first = first.map(|i| model.list[i].0);
                    model.set(first);
                }
                _ => {
                    m.pop_trap();
                    if let Some((_, previous)) = model.traps.pop() {
                        let previous = previous.filter(|&id| model.find(id).is_some());
                        model.set(previous);
                    }
                }
            }
            assert_eq!(m.focused(), model.focused, "{}", context(&history));
            m.step(1.0 / 60.0);
            if invisible && let Some(l) = m.ring_lens() {
                appearances += 1;
                assert_eq!(
                    Some((l.x, l.y)),
                    model.ring(),
                    "glided in, {}",
                    context(&history)
                );
            }
            if roll(5) == 0 {
                settled += 1;
                settle(&mut m);
                assert_eq!(
                    m.ring_lens().map(|l| (l.x, l.y, l.opacity)),
                    model.ring().map(|(x, y)| (x, y, 1.0)),
                    "{}",
                    context(&history)
                );
            }
        }
    }
    assert!(
        appearances > 3000 && settled > 30_000,
        "{appearances} {settled}"
    );
}

#[test]
fn hostile_numbers_never_reach_the_ring() {
    let values = [
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
        f32::MAX,
        -f32::MAX,
        -5.0,
        0.0,
    ];
    let mut m = FocusManager::default();
    m.register(1, at(50.0, 50.0), 2.0);
    tab(&mut m);
    for (i, &v) in values.iter().cycle().take(60).enumerate() {
        let raw = UiRect {
            x: v,
            y: -v,
            width: v,
            height: v,
        };
        m.register(1 + (i % 2) as u32, raw, v);
        tab(&mut m);
        m.move_towards(ARROWS[i % 4]);
        down(&mut m, v, v);
        tab(&mut m);
        m.step(values[(i / 3) % values.len()]);
        m.step(1.0 / 60.0);
        if let Some(l) = m.ring_lens() {
            let out = [l.x, l.y, l.width, l.height, l.corner_radius, l.opacity];
            assert!(out.iter().all(|n| n.is_finite()), "{v} {out:?}");
            assert!(l.width >= 0.0 && l.height >= 0.0 && l.corner_radius >= 0.0);
            assert!((0.0..=1.0).contains(&l.opacity));
        }
    }
    // Non-finite bounds count as 0.
    let mut m = FocusManager::new();
    let raw = UiRect {
        x: f32::NAN,
        y: 30.0,
        width: f32::INFINITY,
        height: 20.0,
    };
    m.register(1, raw, f32::NAN);
    tab(&mut m);
    settle(&mut m);
    let l = lens(&m);
    assert_eq!(
        (l.x, l.y, l.width, l.height, l.corner_radius),
        (-3.0, 27.0, 6.0, 26.0, 3.0)
    );
}
