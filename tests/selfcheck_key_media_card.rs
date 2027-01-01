use vitrum::KeyCode;
use vitrum::components::{GlassButton, GlassMediaCard, GlassSlider, MediaEvent, UiRect};

const TOGGLES: [KeyCode; 2] = [KeyCode::Space, KeyCode::Enter];
const SEEKS: [KeyCode; 6] = [
    KeyCode::Left,
    KeyCode::Right,
    KeyCode::Home,
    KeyCode::End,
    KeyCode::PageUp,
    KeyCode::PageDown,
];
const IGNORED: [KeyCode; 7] = [
    KeyCode::Up,
    KeyCode::Down,
    KeyCode::Tab,
    KeyCode::Escape,
    KeyCode::Backspace,
    KeyCode::Delete,
    KeyCode::Char('k'),
];

fn card() -> GlassMediaCard {
    GlassMediaCard::new(UiRect::new(0.0, 0.0, 320.0, 120.0))
}

/// The play button and scrubber the card above builds, on their own.
fn button() -> GlassButton {
    GlassButton::pill(UiRect::new(16.0, 64.0, 40.0, 40.0))
}

fn slider(value: f32) -> GlassSlider {
    GlassSlider::new(UiRect::new(70.0, 74.0, 234.0, 20.0), value)
}

/// A card and its twin slider, both brought to the same position by keys.
fn at(start: KeyCode, pages: usize) -> (GlassMediaCard, GlassSlider) {
    let (mut c, mut s) = (card(), slider(0.0));
    for key in std::iter::once(start).chain(std::iter::repeat_n(KeyCode::PageUp, pages)) {
        c.on_key(key);
        s.on_key(key);
    }
    (c, s)
}

#[test]
fn space_and_enter_toggle_and_pulse_like_the_button() {
    for key in TOGGLES {
        let (mut c, mut b) = (card(), button());
        let thumb = c.lenses()[1];
        for playing in [true, false, true] {
            assert_eq!(
                c.on_key(key),
                Some(MediaEvent::TogglePlay(playing)),
                "{key:?}"
            );
            assert_eq!(c.is_playing(), playing);
            assert!(b.on_key(key));
            for dt in [0.05, 0.05, 0.05, 1.0] {
                c.step(dt);
                b.step(dt);
                assert_eq!(c.lenses()[0], b.lens_spec(), "{key:?} dt {dt}");
            }
        }
        assert_eq!(c.lenses()[1], thumb, "{key:?} moved the thumb");
    }
    let mut c = card();
    c.on_key(KeyCode::Space);
    c.step(0.05);
    assert_ne!(c.lenses()[0], card().lenses()[0], "no press pulse");
}

#[test]
fn seek_keys_act_like_the_slider_and_stop_at_the_ends() {
    let starts = [(KeyCode::Home, 0), (KeyCode::Home, 5), (KeyCode::End, 0)];
    for (start, pages) in starts {
        for key in SEEKS {
            let (mut c, mut s) = at(start, pages);
            let play = c.lenses()[0];
            let expected = s.on_key(key).map(MediaEvent::Seek);
            assert_eq!(c.on_key(key), expected, "{start:?}+{pages} {key:?}");
            c.step(0.05);
            s.step(0.05);
            assert_eq!(
                c.lenses(),
                [play, s.thumb_lens()],
                "{start:?}+{pages} {key:?}"
            );
            assert!(!c.is_playing());
        }
    }
    for (start, keys) in [
        (
            KeyCode::Home,
            [KeyCode::Left, KeyCode::Home, KeyCode::PageDown],
        ),
        (
            KeyCode::End,
            [KeyCode::Right, KeyCode::End, KeyCode::PageUp],
        ),
    ] {
        for key in keys {
            let (mut c, _) = at(start, 0);
            let before = c.lenses();
            assert_eq!(c.on_key(key), None, "{start:?} {key:?}");
            assert_eq!(c.lenses(), before);
        }
    }
}

#[test]
fn other_keys_change_nothing() {
    for key in IGNORED {
        for pages in [0, 5, 10] {
            let (mut c, _) = at(KeyCode::Home, pages);
            c.on_key(KeyCode::Space);
            c.step(1.0);
            let before = c.lenses();
            assert_eq!(c.on_key(key), None, "{key:?}");
            c.step(0.0);
            assert_eq!(c.lenses(), before, "{key:?}");
            assert!(c.is_playing(), "{key:?}");
        }
    }
}
