//! A repeated pointer move at the same point must leave what the keys set.

use vitrum::components::{GlassCombobox, PointerEvent, UiRect};
use vitrum::{KeyCode, Modifiers};

use KeyCode::{Down, Enter, PageDown, PageUp, Up};

/// (options, rows shown)
const SIZES: [(usize, usize); 4] = [(2, 5), (5, 5), (30, 4), (30, 1)];

fn combo(count: usize, rows: usize) -> GlassCombobox {
    let options = (0..count).map(|i| format!("item {i}")).collect();
    GlassCombobox::new(UiRect::new(10.0, 10.0, 200.0, 30.0), options, 20.0, rows)
}

fn opened(count: usize, rows: usize) -> GlassCombobox {
    let mut c = combo(count, rows);
    key(&mut c, Down);
    c
}

fn key(c: &mut GlassCombobox, k: KeyCode) -> Option<usize> {
    c.on_key(Modifiers::NONE, k)
}

/// A point in the `shown`th row on screen, whether or not the list is open.
fn point(shown: usize) -> (f32, f32) {
    (60.0, 44.0 + 20.0 * shown as f32 + 10.0)
}

fn move_to(c: &mut GlassCombobox, (x, y): (f32, f32)) {
    c.on_pointer(PointerEvent::Move { x, y });
}

fn state(c: &GlassCombobox) -> (Option<usize>, std::ops::Range<usize>) {
    (c.highlighted(), c.visible_rows())
}

#[test]
fn keys_keep_the_highlight_until_the_pointer_moves() {
    // What may arrive between two equal moves without making the second one count.
    let between = [
        None,
        Some(PointerEvent::Up { x: 61.0, y: 55.0 }),
        Some(PointerEvent::Move {
            x: f32::NAN,
            y: 54.0,
        }),
        Some(PointerEvent::Move {
            x: 60.0,
            y: f32::INFINITY,
        }),
        Some(PointerEvent::Down {
            x: f32::NAN,
            y: 54.0,
        }),
        Some(PointerEvent::Down {
            x: 60.0,
            y: f32::NEG_INFINITY,
        }),
    ];
    for (count, rows) in SIZES {
        for shown in 0..rows.min(count) {
            for a in [Down, Up, PageDown, PageUp] {
                for b in [Down, Up, PageDown, PageUp] {
                    for event in between {
                        let case = (count, rows, shown, a, b, event);
                        let mut c = opened(count, rows);
                        let at = point(shown);
                        move_to(&mut c, at);
                        assert_eq!(c.highlighted(), Some(shown), "{case:?}");
                        key(&mut c, a);
                        key(&mut c, b);
                        let by_keys = state(&c);
                        if let Some(event) = event {
                            c.on_pointer(event);
                        }
                        move_to(&mut c, at);
                        assert_eq!(state(&c), by_keys, "{case:?}");
                        let want = by_keys.0.map(|i| c.matches()[i]);
                        assert_eq!(key(&mut c, Enter), want, "{case:?}");
                    }
                }
            }
        }
    }
}

#[test]
fn a_move_to_another_point_takes_the_highlight_back() {
    for (dx, dy) in [(0.5, 0.0), (-0.5, 0.0), (0.0, 0.5), (0.0, -0.5)] {
        let mut c = opened(5, 5);
        let (x, y) = point(2);
        move_to(&mut c, (x, y));
        key(&mut c, Down);
        move_to(&mut c, (x + dx, y + dy));
        assert_eq!(c.highlighted(), Some(2), "{dx} {dy}");
    }
}

#[test]
fn a_list_changing_under_a_resting_pointer_highlights_nothing_new() {
    type Change = fn(&mut GlassCombobox);
    let changes: [(&str, Change); 3] = [
        ("key opens", |c| {
            key(c, Down);
        }),
        ("typing", |c| {
            c.type_char('i');
        }),
        ("new options", |c| {
            c.set_options(vec!["a".into(), "b".into(), "c".into()]);
        }),
    ];
    for (name, change) in changes {
        for open in [false, true] {
            let mut c = if open { opened(5, 5) } else { combo(5, 5) };
            move_to(&mut c, point(1));
            change(&mut c);
            let before = state(&c);
            move_to(&mut c, point(1));
            assert_eq!(state(&c), before, "{name}, open {open}");
            move_to(&mut c, point(0));
            move_to(&mut c, point(1));
            let want = c.is_open().then_some(1);
            assert_eq!(c.highlighted(), want, "{name}, open {open}");
        }
    }
}

#[test]
fn a_press_records_its_point_and_leave_forgets_it() {
    let (x, y) = point(1);
    // A press with no move before it, as from touch, chooses the row.
    let mut c = opened(5, 5);
    assert_eq!(c.on_pointer(PointerEvent::Down { x, y }), Some(1));
    assert!(!c.is_open());
    c.set_options(vec!["item 1".into(), "item 12".into()]);
    key(&mut c, Down);
    move_to(&mut c, (x, y));
    assert_eq!(c.highlighted(), Some(0));

    // Leave changes nothing by itself; the same point then counts again.
    let mut c = opened(5, 5);
    move_to(&mut c, (x, y));
    key(&mut c, Down);
    c.on_pointer(PointerEvent::Leave);
    assert_eq!(c.highlighted(), Some(2));
    move_to(&mut c, (x, y));
    assert_eq!(c.highlighted(), Some(1));

    // A move off the rows keeps the highlight, and the way back counts.
    key(&mut c, Down);
    move_to(&mut c, (500.0, 500.0));
    assert_eq!(c.highlighted(), Some(2));
    move_to(&mut c, (x, y));
    assert_eq!(c.highlighted(), Some(1));
}

/// A repeated move must be as if it had never been sent, whatever happens in
/// between: one combobox gets every event, its twin all but the repeats, `Up`
/// and the non-finite ones, and the two must stay equal in every field.
#[test]
fn a_repeated_move_is_as_if_never_sent() {
    let points = [
        point(0),
        point(1),
        point(2),
        (60.5, point(1).1), // Half a pixel beside another one.
        (60.0, 44.0),       // The edge of the first row.
        (110.0, 25.0),      // The field.
        (500.0, 500.0),
        (-0.0, 55.0),
        (0.0, 55.0),
        (f32::NAN, 55.0),
        (60.0, f32::INFINITY),
    ];
    let keys = [
        Down,
        Up,
        PageDown,
        PageUp,
        Enter,
        KeyCode::Escape,
        KeyCode::Left,
        KeyCode::Backspace,
    ];
    let (mut steps, mut repeats, mut taken) = (0, 0, 0);
    let mut seed = 0x9e37_79b9_u32;
    let mut pick = move |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed as usize % n
    };
    for run in 0..400 {
        let (count, rows) = SIZES[run % SIZES.len()];
        let mut all = opened(count, rows);
        let mut twin = all.clone();
        let mut last = None;
        let mut log = Vec::new();
        for _ in 0..150 {
            steps += 1;
            let choice = pick(12);
            if choice < 7 {
                let (x, y) = points[pick(points.len())];
                let event = match choice {
                    0..=3 => PointerEvent::Move { x, y },
                    4 => PointerEvent::Down { x, y },
                    5 => PointerEvent::Up { x, y },
                    _ => PointerEvent::Leave,
                };
                log.push(format!("{event:?}"));
                let finite = x.is_finite() && y.is_finite();
                let repeat = matches!(event, PointerEvent::Move { .. }) && last == Some((x, y));
                let skip = match event {
                    PointerEvent::Leave => false,
                    PointerEvent::Up { .. } => true,
                    _ => !finite || repeat,
                };
                match event {
                    PointerEvent::Leave => last = None,
                    PointerEvent::Move { .. } | PointerEvent::Down { .. } if finite => {
                        last = Some((x, y));
                    }
                    _ => {}
                }
                repeats += usize::from(repeat);
                let under = all
                    .visible_rows()
                    .find(|&i| all.row_bounds(i).hit_test(x, y, 0.0));
                let chosen = all.on_pointer(event);
                if skip {
                    assert_eq!(chosen, None, "run {run}: {log:?}");
                } else {
                    assert_eq!(chosen, twin.on_pointer(event), "run {run}: {log:?}");
                }
                if matches!(event, PointerEvent::Move { .. }) && !skip && under.is_some() {
                    taken += 1;
                    assert_eq!(all.highlighted(), under, "run {run}: {log:?}");
                }
            } else if choice < 10 {
                let k = keys[pick(keys.len())];
                log.push(format!("{k:?}"));
                assert_eq!(key(&mut all, k), key(&mut twin, k), "run {run}: {log:?}");
            } else if choice == 10 {
                let c = ['i', '1', 'z'][pick(3)];
                log.push(format!("type {c}"));
                assert_eq!(all.type_char(c), twin.type_char(c), "run {run}: {log:?}");
            } else {
                let n = pick(8);
                log.push(format!("{n} options"));
                let options: Vec<String> = (0..n).map(|i| format!("item {i}")).collect();
                all.set_options(options.clone());
                twin.set_options(options);
                all.step(0.01);
                twin.step(0.01);
            }
            // -0.0 and 0.0 are one point; only the stored sign may differ.
            let seen = |c: &GlassCombobox| format!("{c:?}").replace("-0.0", "0.0");
            assert_eq!(seen(&all), seen(&twin), "run {run}: {log:?}");
        }
    }
    assert_eq!(steps, 400 * 150);
    assert!(repeats > 500 && taken > 500, "{repeats} {taken}");
}
