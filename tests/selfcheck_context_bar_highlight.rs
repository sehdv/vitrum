//! The highlighted action of the context bar: what an application can read and draw.

use vitrum::components::{GlassContextBar, PointerEvent, UiRect};
use vitrum::{KeyCode, LensSpec};

const DT: f32 = 1.0 / 60.0;
const WIDTHS: [f32; 3] = [60.0, 200.0, 480.0];

fn show(bar: &mut GlassContextBar, x: f32, w: f32) {
    bar.show_above(
        UiRect::new(x, 200.0, 60.0, 20.0),
        w,
        36.0,
        UiRect::new(0.0, 0.0, 900.0, 600.0),
    );
}

fn settle(bar: &mut GlassContextBar) {
    for _ in 0..240 {
        bar.step(DT);
    }
}

fn shown(count: usize, w: f32) -> GlassContextBar {
    let mut bar = GlassContextBar::new(count);
    show(&mut bar, 300.0, w);
    settle(&mut bar);
    bar
}

/// The pointer move onto the middle of action `i`.
fn over(bar: &GlassContextBar, count: usize, i: usize) -> PointerEvent {
    let b = bar.bar_lens().expect("visible bar");
    PointerEvent::Move {
        x: b.x + b.width * (i as f32 + 0.5) / count as f32,
        y: b.y + 0.5 * b.height,
    }
}

/// The highlight must cover slot `i`, inset by 3 px, with the bar's opacity.
fn assert_on(bar: &GlassContextBar, count: usize, i: usize, what: &str) {
    assert_eq!(bar.hovered(), Some(i), "{what}");
    assert_eq!(bar.clone().on_key(KeyCode::Enter), Some(i), "{what}");
    let b = bar.bar_lens().expect("visible bar");
    let l = bar.hover_lens().expect(what);
    let slot = (b.width - 6.0) / count as f32;
    let height = b.height - 6.0;
    for (got, want) in [
        (l.x, b.x + 3.0 + slot * i as f32),
        (l.y, b.y + 3.0),
        (l.width, slot),
        (l.height, height),
        (l.corner_radius, 0.5 * slot.min(height)),
        (l.opacity, b.opacity),
        (l.refraction_boost, 1.3),
        (l.rim_boost, 1.4),
    ] {
        assert!((got - want).abs() < 0.01, "{what}: {got} for {want}, {l:?}");
    }
    assert_eq!(l.tint_rgba, [0.0; 4], "{what}");
    assert!(
        l.x >= b.x && l.x + l.width <= b.x + b.width + 0.01,
        "{what}"
    );
}

fn assert_none(bar: &GlassContextBar, what: &str) {
    assert_eq!(bar.hovered(), None, "{what}");
    assert_eq!(bar.hover_lens(), None::<LensSpec>, "{what}");
}

#[test]
fn every_action_has_its_own_highlight_by_key_and_pointer() {
    for count in 1..=8 {
        for w in WIDTHS {
            let fresh = shown(count, w);
            assert_none(&fresh, "just shown");
            let mut keyed = fresh.clone();
            for i in 0..count {
                let what = format!("{count} actions, {w} px, action {i}");
                keyed.on_key(KeyCode::Right);
                settle(&mut keyed);
                assert_on(&keyed, count, i, &what);

                let mut pointed = fresh.clone();
                pointed.on_pointer(over(&fresh, count, i));
                settle(&mut pointed);
                assert_eq!(pointed.hover_lens(), keyed.hover_lens(), "{what}");
            }
            for (key, i) in [
                (KeyCode::Home, 0),
                (KeyCode::Left, count - 1),
                (KeyCode::End, count - 1),
            ] {
                keyed.on_key(key);
                settle(&mut keyed);
                assert_on(&keyed, count, i, &format!("{count}, {w}, {key:?}"));
            }
        }
    }
}

#[test]
fn nothing_is_highlighted_once_it_ended() {
    type End = fn(&mut GlassContextBar);
    let ends: [(&str, End); 7] = [
        ("leave", |b| {
            b.on_pointer(PointerEvent::Leave);
        }),
        ("move off", |b| {
            b.on_pointer(PointerEvent::Move { x: 1.0, y: 1.0 });
        }),
        ("hide", GlassContextBar::hide),
        ("escape", |b| {
            b.on_key(KeyCode::Escape);
        }),
        ("enter", |b| {
            b.on_key(KeyCode::Enter);
        }),
        ("click", |b| {
            let event = over(b, 4, 1);
            let PointerEvent::Move { x, y } = event else {
                unreachable!()
            };
            assert_eq!(b.on_pointer(PointerEvent::Down { x, y }), Some(1));
        }),
        ("press outside", |b| {
            b.on_pointer(PointerEvent::Down { x: 1.0, y: 1.0 });
        }),
    ];
    for (what, end) in ends {
        let mut bar = shown(4, 200.0);
        bar.on_key(KeyCode::End);
        end(&mut bar);
        assert_none(&bar, what);
        // Also while a closing bar is still fading.
        bar.step(DT);
        assert_none(&bar, what);
    }

    let mut never = GlassContextBar::new(4);
    never.on_key(KeyCode::Right);
    never.on_pointer(PointerEvent::Move { x: 20.0, y: 18.0 });
    assert_none(&never, "never shown");
}

#[test]
fn no_lens_before_the_bar_can_be_seen() {
    let mut bar = GlassContextBar::new(3);
    show(&mut bar, 300.0, 200.0);
    bar.on_key(KeyCode::Right);
    assert_eq!(bar.hovered(), Some(0));
    assert!(bar.bar_lens().is_none() && bar.hover_lens().is_none());
    assert!(bar.step(DT), "fading in");
    assert_on(&bar, 3, 0, "first frame");
}

#[test]
fn the_first_highlight_starts_on_its_action() {
    type Before = fn(&mut GlassContextBar);
    let befores: [(&str, Before); 6] = [
        ("new", |_| {}),
        ("after leave", |b| {
            b.on_pointer(PointerEvent::Leave);
        }),
        ("after a move off", |b| {
            b.on_pointer(PointerEvent::Move { x: 1.0, y: 1.0 });
        }),
        ("re-shown while open", |b| show(b, 700.0, 480.0)),
        ("re-shown after hide", |b| {
            b.hide();
            settle(b);
            show(b, 40.0, 60.0);
        }),
        ("re-shown while fading", |b| {
            b.hide();
            b.step(DT);
            show(b, 600.0, 200.0);
        }),
    ];
    for (what, before) in befores {
        let mut bar = shown(4, 200.0);
        if what != "new" {
            bar.on_key(KeyCode::End);
            settle(&mut bar);
        }
        before(&mut bar);
        settle(&mut bar);
        bar.on_key(KeyCode::Right);
        assert_on(&bar, 4, 0, what);
        bar.step(DT);
        assert_on(&bar, 4, 0, what);
    }
}

#[test]
fn from_one_action_to_another_it_glides() {
    for (from, to) in [(0, 1), (0, 3), (3, 0), (2, 1)] {
        let mut bar = shown(4, 200.0);
        bar.on_pointer(over(&bar, 4, from));
        let start = bar.hover_lens().expect("highlight").x;
        bar.on_pointer(over(&bar, 4, to));
        assert_eq!(bar.hovered(), Some(to));
        assert_eq!(bar.hover_lens().expect("highlight").x, start, "no jump");
        assert!(bar.step(DT), "animating");
        let mid = bar.hover_lens().expect("highlight").x;
        settle(&mut bar);
        assert_on(&bar, 4, to, "settled");
        let end = bar.hover_lens().expect("highlight").x;
        assert!(
            mid > start.min(end) && mid < start.max(end),
            "{from} to {to}: {start} {mid} {end}"
        );
        assert!(!bar.step(DT), "at rest");
    }
}

/// Where the open bar is, also before its first step.
fn frame(bar: &GlassContextBar) -> LensSpec {
    let mut b = bar.clone();
    settle(&mut b);
    b.bar_lens().expect("open bar")
}

/// Every order of four inputs against a model of which action is highlighted.
#[test]
fn any_order_of_inputs_keeps_the_highlight_true_and_inside() {
    const OPS: usize = 16;
    let view = UiRect::new(-900.0, -600.0, 1800.0, 1200.0);
    let mut cases = 0;
    for (count, w, h) in [(1, 480.0, 36.0), (3, 60.0, 200.0), (8, 200.0, f32::NAN)] {
        let open = |bar: &mut GlassContextBar, x: f32| {
            bar.show_above(UiRect::new(x, 100.0, 60.0, 20.0), w, h, view);
        };
        for code in 0..OPS.pow(4) {
            let mut bar = GlassContextBar::new(count);
            open(&mut bar, 300.0);
            let (mut visible, mut at) = (true, None::<usize>);
            let mut rest = code;
            let mut trace = Vec::new();
            for _ in 0..4 {
                let op = rest % OPS;
                rest /= OPS;
                trace.push(op);
                let what = format!("{count} actions, {w} x {h}, ops {trace:?}");
                let before = at;
                let last = count - 1;
                let key = |bar: &mut GlassContextBar, key| bar.on_key(key);
                let mut moved = |bar: &mut GlassContextBar, to: Option<usize>| {
                    let f = visible.then(|| frame(bar));
                    let (x, y) = match (to, f) {
                        (Some(i), Some(f)) => (
                            f.x + f.width * (i as f32 + 0.5) / count as f32,
                            f.y + 0.5 * f.height,
                        ),
                        _ => (-5000.0, -5000.0),
                    };
                    assert_eq!(bar.on_pointer(PointerEvent::Move { x, y }), None);
                    if visible {
                        at = to;
                    }
                };
                let mut want = None;
                let mut got = None;
                let mut close = false;
                match op {
                    0..=3 => {
                        let (k, to) = [
                            (KeyCode::Right, before.map_or(0, |i| (i + 1) % count)),
                            (
                                KeyCode::Left,
                                before.and_then(|i| i.checked_sub(1)).unwrap_or(last),
                            ),
                            (KeyCode::Home, 0),
                            (KeyCode::End, last),
                        ][op];
                        got = key(&mut bar, k);
                        if visible {
                            at = Some(to);
                        }
                    }
                    4 | 5 => {
                        want = before;
                        got = key(&mut bar, [KeyCode::Enter, KeyCode::Space][op - 4]);
                        close = before.is_some();
                    }
                    6 => {
                        got = key(&mut bar, KeyCode::Escape);
                        close = true;
                    }
                    7 => moved(&mut bar, Some(0)),
                    8 => moved(&mut bar, Some(last)),
                    9 => moved(&mut bar, None),
                    10 => {
                        got = bar.on_pointer(PointerEvent::Leave);
                        at = None;
                    }
                    11 => {
                        bar.step(DT);
                    }
                    12 => {
                        open(&mut bar, -700.0);
                        (visible, at) = (true, None);
                    }
                    13 => {
                        bar.hide();
                        close = true;
                    }
                    14 => {
                        let x = f32::NAN;
                        got = bar.on_pointer(PointerEvent::Up { x, y: x });
                    }
                    _ => {
                        got = bar.on_pointer(PointerEvent::Down {
                            x: -5000.0,
                            y: -5000.0,
                        });
                        close = true;
                    }
                }
                if close {
                    (visible, at) = (false, None);
                }
                assert_eq!(got, want, "{what}");
                assert_eq!(bar.hovered(), at, "{what}");
                let lens = bar.hover_lens();
                let frame = bar.bar_lens();
                assert_eq!(lens.is_some(), at.is_some() && frame.is_some(), "{what}");
                if let (Some(l), Some(f), Some(i)) = (lens, frame, at) {
                    assert_eq!(l.opacity, f.opacity, "{what}");
                    assert!(
                        l.x >= f.x
                            && l.y >= f.y
                            && l.x + l.width <= f.x + f.width + 0.01
                            && l.y + l.height <= f.y + f.height + 0.01,
                        "{what}: {l:?} outside {f:?}"
                    );
                    assert!(
                        l.corner_radius <= 0.5 * l.width.min(l.height) + 0.01,
                        "{what}: {l:?}"
                    );
                    if before.is_none() {
                        let slot = (f.width - 6.0) / count as f32;
                        assert!(
                            (l.x - (f.x + 3.0 + slot * i as f32)).abs() < 0.01
                                && (l.width - slot).abs() < 0.01,
                            "{what}: glided in, {l:?}"
                        );
                    }
                }
            }
            cases += 1;
        }
    }
    assert_eq!(cases, 3 * OPS.pow(4));
}

#[test]
fn odd_sizes_and_places_give_a_usable_lens_or_none() {
    let view = UiRect::new(0.0, 0.0, 900.0, 600.0);
    let odd = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -1e9, 0.0, 1e9];
    let mut cases = 0;
    for count in [0, 1, 7, 500, usize::MAX] {
        for a in odd {
            for (sx, sy, w, h) in [
                (a, 200.0, 200.0, 36.0),
                (300.0, a, 200.0, 36.0),
                (300.0, 200.0, a, 36.0),
                (300.0, 200.0, 200.0, a),
            ] {
                let what = format!("{count} actions, {sx} {sy} {w} {h}");
                let mut bar = GlassContextBar::new(count);
                bar.show_above(UiRect::new(sx, sy, 60.0, 20.0), w, h, view);
                settle(&mut bar);
                for key in [KeyCode::Right, KeyCode::End, KeyCode::Home, KeyCode::Left] {
                    bar.on_key(key);
                    settle(&mut bar);
                    assert_eq!(
                        bar.hovered().is_some(),
                        bar.hover_lens().is_some(),
                        "{what}"
                    );
                    if let Some(l) = bar.hover_lens() {
                        let all = [l.x, l.y, l.width, l.height, l.corner_radius];
                        assert!(all.iter().all(|v| v.is_finite()), "{what}: {l:?}");
                        assert!(l.width >= 1.0 && l.height >= 1.0, "{what}: {l:?}");
                    }
                }
                cases += 1;
            }
        }
    }
    assert_eq!(cases, 5 * 6 * 4);
}
