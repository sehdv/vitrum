//! Liquid glass compact media mini-player.

use crate::components::{UiRect, finite_or};
use crate::lens::LensSpec;

/// Compact glass media mini-player.
#[derive(Debug, Clone)]
pub struct GlassMiniPlayer {
    bounds: UiRect,
    playing: bool,
    progress: f32,
}

impl GlassMiniPlayer {
    /// Creates a mini-player at `bounds`.
    #[must_use]
    pub fn new(bounds: UiRect, playing: bool, progress: f32) -> Self {
        Self {
            bounds,
            playing,
            progress: finite_or(progress, 0.0).clamp(0.0, 1.0),
        }
    }

    /// Toggles play/pause.
    pub fn toggle_play(&mut self) {
        self.playing = !self.playing;
    }

    /// Returns whether playing.
    #[must_use]
    pub fn is_playing(&self) -> bool {
        self.playing
    }

    /// Returns normalized progress (`0.0..=1.0`).
    #[must_use]
    pub fn progress(&self) -> f32 {
        self.progress
    }

    /// Produces a [`LensSpec`] for the mini-player pill.
    #[must_use]
    pub fn lens_spec(&self) -> LensSpec {
        LensSpec::capsule(
            self.bounds.x,
            self.bounds.y,
            self.bounds.width,
            self.bounds.height,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mini_player_toggles() {
        let mut mp = GlassMiniPlayer::new(UiRect::new(0.0, 0.0, 220.0, 44.0), false, 0.4);
        mp.toggle_play();
        assert!(mp.is_playing());
    }
}
