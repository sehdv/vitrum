//! Spatial liquid-glass media mini-player card combining a squircle card, play/pause button,
//! and magnifying scrub slider.

use crate::components::{CardElevation, GlassButton, GlassCard, GlassSlider, PointerEvent, UiRect};
use crate::keybind::KeyCode;
use crate::lens::LensSpec;
use crate::shape::{DropShadow, GlassShape};

/// Events emitted by [`GlassMediaCard`] interaction.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MediaEvent {
    TogglePlay(bool),
    Seek(f32),
}

/// Composed liquid-glass media player card with integrated play button and scrub lens.
#[derive(Debug, Clone)]
pub struct GlassMediaCard {
    card: GlassCard,
    play_btn: GlassButton,
    scrubber: GlassSlider,
    playing: bool,
}

impl GlassMediaCard {
    /// Creates a floating media card at `bounds`.
    #[must_use]
    pub fn new(bounds: UiRect) -> Self {
        let pad = 16.0;
        let btn_size = 40.0;
        let play_rect = UiRect::new(
            bounds.x + pad,
            bounds.y + bounds.height - pad - btn_size,
            btn_size,
            btn_size,
        );
        let scrub_x = play_rect.x + btn_size + 14.0;
        let scrub_w = (bounds.x + bounds.width - pad - scrub_x).max(40.0);
        let scrub_rect = UiRect::new(scrub_x, play_rect.center()[1] - 10.0, scrub_w, 20.0);

        Self {
            card: GlassCard::new(bounds, 22.0, CardElevation::Floating),
            play_btn: GlassButton::pill(play_rect),
            scrubber: GlassSlider::new(scrub_rect, 0.0),
            playing: false,
        }
    }

    /// Processes pointer input across the card, play button, and scrubber.
    pub fn on_pointer(&mut self, event: PointerEvent) -> Option<MediaEvent> {
        self.card.on_pointer(event);
        if self.play_btn.on_pointer(event) {
            self.playing = !self.playing;
            return Some(MediaEvent::TogglePlay(self.playing));
        }
        if let Some(pos) = self.scrubber.on_pointer(event) {
            return Some(MediaEvent::Seek(pos));
        }
        None
    }

    /// `Enter` and `Space` click play/pause; `Left`, `Right`, `Home`, `End` and the
    /// page keys seek as on [`GlassSlider::on_key`]. Other keys do nothing.
    pub fn on_key(&mut self, key: KeyCode) -> Option<MediaEvent> {
        match key {
            // The slider also takes these; the card does not.
            KeyCode::Up | KeyCode::Down => None,
            _ if self.play_btn.on_key(key) => {
                self.playing = !self.playing;
                Some(MediaEvent::TogglePlay(self.playing))
            }
            _ => self.scrubber.on_key(key).map(MediaEvent::Seek),
        }
    }

    /// Advances all child springs by `dt_secs`. Returns `true` while animating.
    pub fn step(&mut self, dt_secs: f32) -> bool {
        let a = self.card.step(dt_secs);
        let b = self.play_btn.step(dt_secs);
        let c = self.scrubber.step(dt_secs);
        a || b || c
    }

    /// Returns the card's squircle [`GlassShape`] and [`DropShadow`].
    #[must_use]
    pub fn surface(&self) -> (GlassShape, DropShadow) {
        (self.card.shape(), self.card.shadow())
    }

    /// Returns the 2 interactive refractive lenses: `[play_button_lens, scrub_thumb_lens]`.
    #[must_use]
    pub fn lenses(&self) -> [LensSpec; 2] {
        [self.play_btn.lens_spec(), self.scrubber.thumb_lens()]
    }

    /// Returns whether playback is active.
    #[must_use]
    pub fn is_playing(&self) -> bool {
        self.playing
    }

    /// Returns the place of the scrubber (`0.0..=1.0`).
    #[must_use]
    pub fn progress(&self) -> f32 {
        self.scrubber.value()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn media_card_toggles_playback_and_seeks_scrubber() {
        let mut player = GlassMediaCard::new(UiRect::new(0.0, 0.0, 320.0, 120.0));
        // Play button sits at (16..56, 64..104)
        assert_eq!(
            player.on_pointer(PointerEvent::Down { x: 36.0, y: 84.0 }),
            None
        );
        assert_eq!(
            player.on_pointer(PointerEvent::Up { x: 36.0, y: 84.0 }),
            Some(MediaEvent::TogglePlay(true))
        );
        assert!(player.is_playing());

        // Scrubber sits at x=70..304, y=74..94
        let ev = player.on_pointer(PointerEvent::Down { x: 187.0, y: 84.0 });
        assert!(matches!(ev, Some(MediaEvent::Seek(v)) if (v - 0.5).abs() < 0.05));
    }
}
