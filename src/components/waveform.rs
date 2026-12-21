//! Liquid glass audio / activity waveform visualizer.

use crate::components::UiRect;
use crate::lens::LensSpec;

/// Glass waveform bar visualizer.
#[derive(Debug, Clone)]
pub struct GlassWaveform {
    bounds: UiRect,
    bars: Vec<f32>,
    playing: bool,
}

impl GlassWaveform {
    /// Creates a waveform with normalized bar heights (`0.0..=1.0`).
    #[must_use]
    pub fn new(bounds: UiRect, bars: Vec<f32>, playing: bool) -> Self {
        let bars = if bars.is_empty() {
            vec![0.35, 0.72, 0.55, 0.90, 0.45, 0.68, 0.82, 0.40]
        } else {
            bars.into_iter().map(|b| b.clamp(0.08, 1.0)).collect()
        };
        Self {
            bounds,
            bars,
            playing,
        }
    }

    /// Toggles playback animation state.
    pub fn toggle_play(&mut self) {
        self.playing = !self.playing;
    }

    /// Returns normalized bar heights.
    #[must_use]
    pub fn bars(&self) -> &[f32] {
        &self.bars
    }

    /// Returns whether playback is active.
    #[must_use]
    pub fn is_playing(&self) -> bool {
        self.playing
    }

    /// Produces a [`LensSpec`] for the waveform container.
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
    fn waveform_toggles_playback() {
        let mut wf = GlassWaveform::new(UiRect::new(0.0, 0.0, 180.0, 36.0), vec![], true);
        assert!(wf.is_playing());
        wf.toggle_play();
        assert!(!wf.is_playing());
    }
}
