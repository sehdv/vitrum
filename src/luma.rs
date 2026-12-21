//! Ultra-low-overhead backdrop luminance and dominant wallpaper color tracker.
//!
//! Reads back a tiny 4x4 (64-byte) sample from the deepest Dual-Kawase blur mip instead of
//! transferring megabytes of full-resolution pixels to the CPU.

use crate::types::compute_bgra_stats;

/// Smoothed backdrop optical reading used for auto dark/light contrast and vibrant tinting.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BackdropReading {
    /// Smoothed Rec.709 luminance in `0.0..=1.0`.
    pub luma: f32,
    /// Smoothed chroma-weighted dominant backdrop RGB in `0.0..=1.0`.
    pub dominant_rgb: [f32; 3],
    /// Hysteresis-stabilized recommendation: `true` if the backdrop is bright enough for dark UI text.
    pub prefers_light_ui: bool,
}

impl Default for BackdropReading {
    fn default() -> Self {
        Self {
            luma: 0.25,
            dominant_rgb: [0.08, 0.09, 0.12],
            prefers_light_ui: false,
        }
    }
}

/// Computes chroma-weighted dominant RGB (`0.0..=1.0`) from a tightly-packed BGRA8 sample buffer.
#[must_use]
pub fn extract_dominant_rgb(bgra: &[u8]) -> Option<[f32; 3]> {
    let chunks = bgra.as_chunks::<4>().0;
    if chunks.is_empty() {
        return None;
    }

    let mut w_sum = 0.0_f64;
    let mut r_sum = 0.0_f64;
    let mut g_sum = 0.0_f64;
    let mut b_sum = 0.0_f64;

    for &[b, g, r, _] in chunks {
        let rf = f64::from(r) / 255.0;
        let gf = f64::from(g) / 255.0;
        let bf = f64::from(b) / 255.0;
        let max_c = rf.max(gf).max(bf);
        let min_c = rf.min(gf).min(bf);
        // Weight saturated pixels higher while keeping neutral backdrops valid (+0.15 floor).
        let weight = (max_c - min_c) * 2.5 + 0.15;
        r_sum += rf * weight;
        g_sum += gf * weight;
        b_sum += bf * weight;
        w_sum += weight;
    }

    if w_sum <= 0.0 {
        return None;
    }
    Some([
        (r_sum / w_sum).clamp(0.0, 1.0) as f32,
        (g_sum / w_sum).clamp(0.0, 1.0) as f32,
        (b_sum / w_sum).clamp(0.0, 1.0) as f32,
    ])
}

/// Exponential-moving-average tracker with hysteresis for flicker-free dark/light switching.
#[derive(Debug, Clone)]
pub struct BackdropTracker {
    reading: BackdropReading,
    initialized: bool,
    smoothing: f32,
    light_enter: f32,
    light_exit: f32,
}

impl Default for BackdropTracker {
    fn default() -> Self {
        Self::new(0.22)
    }
}

impl BackdropTracker {
    /// Creates a tracker with EMA smoothing factor `smoothing` (`0.05..=1.0`).
    #[must_use]
    pub fn new(smoothing: f32) -> Self {
        let smoothing = if smoothing.is_finite() {
            smoothing.clamp(0.05, 1.0)
        } else {
            0.22
        };
        Self {
            reading: BackdropReading::default(),
            initialized: false,
            smoothing,
            light_enter: 0.56,
            light_exit: 0.44,
        }
    }

    /// Updates the tracker from a tiny BGRA8 sample buffer and returns the smoothed reading.
    pub fn ingest_bgra(&mut self, bgra: &[u8]) -> BackdropReading {
        let Some(stats) = compute_bgra_stats(bgra) else {
            return self.reading;
        };
        let dominant = extract_dominant_rgb(bgra).unwrap_or(self.reading.dominant_rgb);
        let luma = stats.mean_luma.clamp(0.0, 1.0);

        if !self.initialized {
            self.reading.luma = luma;
            self.reading.dominant_rgb = dominant;
            self.reading.prefers_light_ui = luma >= 0.50;
            self.initialized = true;
            return self.reading;
        }

        let a = self.smoothing;
        self.reading.luma += (luma - self.reading.luma) * a;
        for i in 0..3 {
            self.reading.dominant_rgb[i] += (dominant[i] - self.reading.dominant_rgb[i]) * a;
        }
        if self.reading.prefers_light_ui {
            if self.reading.luma < self.light_exit {
                self.reading.prefers_light_ui = false;
            }
        } else if self.reading.luma > self.light_enter {
            self.reading.prefers_light_ui = true;
        }
        self.reading
    }

    /// Returns the latest smoothed [`BackdropReading`].
    #[must_use]
    pub fn reading(&self) -> BackdropReading {
        self.reading
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extract_dominant_rgb_favors_saturated_accent_over_gray() {
        // 3 neutral gray pixels + 1 vivid blue pixel (BGRA: 255, 20, 10, 255)
        let bgra = [
            128, 128, 128, 255, // gray
            128, 128, 128, 255, // gray
            128, 128, 128, 255, // gray
            255, 20, 10, 255, // vivid blue
        ];
        let rgb = extract_dominant_rgb(&bgra).expect("valid pixels");
        assert!(
            rgb[2] > rgb[0] + 0.35 && rgb[2] > rgb[1] + 0.35,
            "blue accent should dominate, got {rgb:?}"
        );
    }

    #[test]
    fn backdrop_tracker_hysteresis_prevents_midtone_flicker() {
        let mut tracker = BackdropTracker::new(1.0);
        // Start dark
        let r1 = tracker.ingest_bgra(&[20, 20, 20, 255]);
        assert!(!r1.prefers_light_ui);

        // Mid-bright (0.52) stays dark because it hasn't crossed light_enter (0.56)
        let r2 = tracker.ingest_bgra(&[133, 133, 133, 255]);
        assert!(!r2.prefers_light_ui);

        // Bright (0.75) switches to light UI
        let r3 = tracker.ingest_bgra(&[192, 192, 192, 255]);
        assert!(r3.prefers_light_ui);

        // Dip to 0.48 stays light UI because it hasn't crossed light_exit (0.44)
        let r4 = tracker.ingest_bgra(&[122, 122, 122, 255]);
        assert!(r4.prefers_light_ui);

        // Dark (0.30) switches back to dark UI
        let r5 = tracker.ingest_bgra(&[76, 76, 76, 255]);
        assert!(!r5.prefers_light_ui);
    }
}
