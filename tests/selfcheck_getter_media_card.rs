//! `GlassMediaCard::progress` gives the place the scrub thumb is drawn at and seeks report.

use vitrum::KeyCode;
use vitrum::components::{GlassMediaCard, MediaEvent, PointerEvent, UiRect};

/// Scrubber left edge and width of a 320x120 card at the origin.
const TRACK: (f32, f32) = (70.0, 234.0);

enum Act {
    Key(KeyCode),
    Pointer(PointerEvent),
    Step(f32),
}

fn down(x: f32) -> Act {
    Act::Pointer(PointerEvent::Down { x, y: 84.0 })
}

fn drag(x: f32) -> Act {
    Act::Pointer(PointerEvent::Move { x, y: 84.0 })
}

fn thumb_centre(card: &GlassMediaCard) -> f32 {
    let lens = card.lenses()[1];
    lens.x + 0.5 * lens.width
}

#[test]
fn progress_is_where_every_input_leaves_the_scrubber() {
    use Act::{Key, Pointer, Step};
    let up = || Pointer(PointerEvent::Up { x: 36.0, y: 84.0 });
    let table = [
        (Key(KeyCode::Left), 0.0),
        (Key(KeyCode::End), 1.0),
        (Key(KeyCode::Right), 1.0),
        (Key(KeyCode::Up), 1.0),
        (Key(KeyCode::Down), 1.0),
        (Key(KeyCode::PageDown), 0.9),
        (Key(KeyCode::Left), 0.89),
        (Key(KeyCode::Space), 0.89),
        (Key(KeyCode::Char('k')), 0.89),
        (Key(KeyCode::Home), 0.0),
        (Key(KeyCode::PageUp), 0.1),
        (drag(300.0), 0.1), // no drag without a press
        (down(187.0), 0.5),
        (drag(f32::NAN), 0.5),
        (drag(f32::INFINITY), 0.5),
        (drag(f32::MAX), 1.0),
        (drag(f32::MIN), 0.0),
        (drag(128.5), 0.25),
        (Step(0.05), 0.25),
        (Step(f32::NAN), 0.25),
        (Step(-1.0), 0.25),
        (Pointer(PointerEvent::Leave), 0.25),
        (drag(300.0), 0.25),
        (down(36.0), 0.25), // play button
        (up(), 0.25),
        (down(f32::NAN), 0.25),
    ];

    let mut card = GlassMediaCard::new(UiRect::new(0.0, 0.0, 320.0, 120.0));
    assert_eq!(card.progress(), 0.0);
    for (row, (act, want)) in table.into_iter().enumerate() {
        let before = card.progress();
        let event = match act {
            Key(key) => card.on_key(key),
            Pointer(event) => card.on_pointer(event),
            Step(dt) => {
                card.step(dt);
                None
            }
        };
        let got = card.progress();
        assert!((got - want).abs() < 1e-4, "row {row}: {got} != {want}");
        match event {
            Some(MediaEvent::Seek(to)) => assert_eq!(got, to, "row {row}"),
            _ => assert_eq!(got, before, "row {row}: moved without a seek"),
        }
        let drawn = TRACK.0 + got * TRACK.1;
        assert!((thumb_centre(&card) - drawn).abs() < 1e-3, "row {row}");
    }
}

#[test]
fn progress_stays_normalized_on_hostile_bounds() {
    for side in [0.0, -50.0, f32::NAN, f32::INFINITY, f32::MAX] {
        let mut card = GlassMediaCard::new(UiRect::new(side, side, side, side));
        assert_eq!(card.progress(), 0.0, "{side}");
        for x in [side, 0.0, f32::NAN, f32::MAX] {
            card.on_pointer(PointerEvent::Down { x, y: x });
            card.on_pointer(PointerEvent::Move { x, y: x });
            assert!((0.0..=1.0).contains(&card.progress()), "{side} {x}");
        }
        card.on_key(KeyCode::End);
        assert_eq!(card.progress(), 1.0, "{side}");
    }
}
