//! `GlassNotificationStack::ids` gives the cards that the keyboard and the pointer act on.

use vitrum::KeyCode;
use vitrum::components::{GlassNotificationStack, NotificationId, PointerEvent};

fn stack(n: usize, max: usize) -> (GlassNotificationStack, Vec<NotificationId>) {
    let mut s = GlassNotificationStack::new([0.0, 0.0], 300.0, 60.0, max);
    let mut pushed: Vec<_> = (0..n).map(|_| s.push(30.0)).collect();
    pushed.reverse();
    (s, pushed)
}

fn run(s: &mut GlassNotificationStack, secs: f32) {
    for _ in 0..(secs / 0.02) as usize {
        s.step(0.02);
    }
}

fn ids(s: &GlassNotificationStack) -> Vec<NotificationId> {
    s.ids().collect()
}

/// The ids in the order that the keyboard walks them.
fn walked(s: &GlassNotificationStack) -> Vec<NotificationId> {
    let mut s = s.clone();
    let mut out = Vec::new();
    s.on_key(KeyCode::Home);
    while let Some(id) = s.highlighted().filter(|id| !out.contains(id)) {
        out.push(id);
        s.on_key(KeyCode::Down);
    }
    out
}

#[test]
fn new_and_push_give_the_cards_top_first_up_to_the_limit() {
    for (pushes, max, shown) in [
        (0, 4, 0),
        (1, 4, 1),
        (4, 4, 4),
        (9, 4, 4),
        (3, 0, 1),
        (20, usize::MAX, 8),
    ] {
        let (s, pushed) = stack(pushes, max);
        assert_eq!(ids(&s), pushed[..shown], "{pushes} pushes, max {max}");
        assert_eq!(walked(&s), ids(&s), "{pushes} pushes, max {max}");
    }
}

#[test]
fn a_card_leaves_the_ids_when_it_starts_to_fade() {
    type Lose = fn(&mut GlassNotificationStack, NotificationId);
    let ways: [(&str, Lose); 4] = [
        ("dismiss", |s, id| assert!(s.dismiss(id))),
        ("click", |s, id| {
            run(s, 2.0);
            let y = s.lenses()[1].y + 30.0;
            assert_eq!(s.on_pointer(PointerEvent::Down { x: 100.0, y }), Some(id));
        }),
        ("Delete", |s, id| {
            s.on_key(KeyCode::Home);
            s.on_key(KeyCode::Down);
            assert_eq!(s.on_key(KeyCode::Delete), Some(id));
        }),
        ("Escape", |s, id| {
            s.on_key(KeyCode::Home);
            s.on_key(KeyCode::Down);
            assert_eq!(s.on_key(KeyCode::Escape), Some(id));
        }),
    ];
    for (name, lose) in ways {
        let (mut s, pushed) = stack(3, 4);
        lose(&mut s, pushed[1]);
        let left = [pushed[0], pushed[2]];
        assert_eq!(ids(&s), left, "{name}");
        assert_eq!(walked(&s), left, "{name}");
        assert_eq!(s.lenses().len(), 3, "{name}: the card is still fading");
        run(&mut s, 2.0);
        assert_eq!(ids(&s), left, "{name}");
        assert_eq!(s.lenses().len(), 2, "{name}");
    }
}

#[test]
fn expiry_and_hostile_input() {
    let mut s = GlassNotificationStack::new([0.0, 0.0], 300.0, 60.0, 4);
    assert!(!s.dismiss(NotificationId(u64::MAX)));
    for key in [KeyCode::Down, KeyCode::End, KeyCode::Delete] {
        assert_eq!(s.on_key(key), None);
    }
    assert!(!s.step(f32::NAN));
    assert_eq!(ids(&s), []);

    let short = s.push(0.2);
    let long = s.push(f32::INFINITY);
    assert!(!s.dismiss(NotificationId(u64::MAX)));
    for dt in [f32::NAN, f32::INFINITY, -1.0] {
        s.step(dt);
    }
    assert!(ids(&s).contains(&long));
    s.step(0.25);
    assert_eq!(ids(&s), [long]);
    assert!(!ids(&s).contains(&short));

    run(&mut s, 70.0);
    assert_eq!(ids(&s), []);
    assert!(s.is_empty());
}
