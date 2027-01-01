//! Where the `m13_access` example draws its labels, and its focus ring around the search.

#[path = "../examples/m13_access.rs"]
#[allow(dead_code)]
mod example;

use example::*;
use vitrum::accesskit::{Action, ActionRequest, NodeId, TreeId};
use vitrum::components::UiRect;
use vitrum::{AccessAction, FocusId, KeyCode, Modifiers};

fn press(app: &mut App, keys: &[KeyCode]) {
    for &key in keys {
        app.key(Modifiers::NONE, key);
    }
}

/// Tab until `id` has the focus.
fn go(app: &mut App, id: FocusId) {
    for _ in 0..8 {
        if app.focused() == Some(id) {
            return;
        }
        press(app, &[KeyCode::Tab]);
    }
    panic!("{id} is not reached by Tab");
}

fn check(app: &App) {
    let labels = app.labels();
    let search = if labels.iter().any(|l| l.text == "Search: open") {
        SEARCH_OPEN_AT
    } else {
        SEARCH_AT
    };
    let controls = [
        RESET_AT,
        SOUND_AT,
        VOLUME_AT,
        SHOW_AT,
        PROGRESS_AT,
        SIZE_AT,
        SECTION_AT,
        search,
    ];
    let rects = label_rects(&labels);
    assert_eq!(rects.len(), labels.len());
    for (i, (label, r)) in labels.iter().zip(&rects).enumerate() {
        let text = &label.text;
        assert_eq!((r.left, r.top), (label.x, label.y), "{text}");
        assert!(r.right > r.left && r.bottom > r.top, "{text} is empty");
        assert!(
            r.left >= 0 && r.top >= 0 && r.right <= WIDTH && r.bottom <= HEIGHT,
            "{text} is cut off: {r:?}"
        );
        for c in controls {
            // The focus ring lies 3 pixels around a control.
            let apart = r.right as f32 <= c.x - 3.0
                || r.left as f32 >= c.x + c.width + 3.0
                || r.bottom as f32 <= c.y - 3.0
                || r.top as f32 >= c.y + c.height + 3.0;
            assert!(apart, "{text} at {r:?} is under {c:?}");
        }
        for o in &rects[i + 1..] {
            let apart =
                r.right <= o.left || r.left >= o.right || r.bottom <= o.top || r.top >= o.bottom;
            assert!(apart, "{text} at {r:?} overlaps {o:?}");
        }
    }
}

#[test]
fn every_label_fits_in_every_state() {
    use KeyCode::{End, Enter, Right, Space};
    let mut app = App::new();
    check(&app);
    // The longest texts: full volume, disabled, and each tab chosen.
    go(&mut app, VOLUME);
    press(&mut app, &[End]);
    check(&app);
    go(&mut app, SOUND);
    press(&mut app, &[Space]);
    assert!(
        app.labels()
            .iter()
            .any(|l| l.text == "Volume 100% (disabled)")
    );
    check(&app);
    go(&mut app, SHOW);
    press(&mut app, &[Space]);
    check(&app);
    for id in [SIZE, SECTION] {
        go(&mut app, id);
        for _ in 0..3 {
            press(&mut app, &[Right]);
            check(&app);
        }
    }
    go(&mut app, SEARCH);
    press(&mut app, &[Enter]);
    check(&app);
}

/// The ring once it has come to rest.
fn ring(app: &mut App) -> UiRect {
    for _ in 0..200 {
        app.ring_after(0.016);
    }
    let l = app.ring_after(0.016).expect("a ring");
    UiRect::new(l.x, l.y, l.width, l.height)
}

fn around(ring: UiRect, at: UiRect) {
    for (got, want) in [
        (ring.x, at.x - 3.0),
        (ring.y, at.y - 3.0),
        (ring.width, at.width + 6.0),
        (ring.height, at.height + 6.0),
    ] {
        assert!((got - want).abs() < 0.5, "{ring:?} is not around {at:?}");
    }
}

#[test]
fn the_ring_follows_the_search_pill() {
    let mut app = App::new();
    go(&mut app, SEARCH);
    around(ring(&mut app), SEARCH_AT);
    for (open, close) in [
        (KeyCode::Enter, KeyCode::Escape),
        (KeyCode::Space, KeyCode::Escape),
    ] {
        press(&mut app, &[open]);
        around(ring(&mut app), SEARCH_OPEN_AT);
        press(&mut app, &[close]);
        around(ring(&mut app), SEARCH_AT);
    }
    // And when assistive technology opens it.
    for (action, at) in [
        (Action::Expand, SEARCH_OPEN_AT),
        (Action::Collapse, SEARCH_AT),
        (Action::Click, SEARCH_OPEN_AT),
    ] {
        app.apply(&AccessAction {
            control: Some(SEARCH),
            request: ActionRequest {
                action,
                target_tree: TreeId::ROOT,
                target_node: NodeId(u64::from(SEARCH) + 1),
                data: None,
            },
        });
        around(ring(&mut app), at);
    }
}
