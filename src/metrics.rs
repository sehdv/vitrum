//! Lightweight runtime telemetry for glass rendering performance and cost control.

use crate::types::CaptureMode;
use crate::visibility::WindowVisibility;

/// Lifecycle status of an attached glass window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowStatus {
    /// Actively rendering glass frames when visible.
    Running,
    /// Temporarily paused because the window is hidden, minimized, cloaked, or occluded.
    Paused(WindowVisibility),
    /// Recovering after a GPU device-lost or monitor-change event.
    Recovering,
    /// Without glass because attaching failed; tried again while the window exists.
    Fallback,
}

/// Snapshot of runtime performance and cost-control telemetry.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GlassMetrics {
    pub frames_rendered: u64,
    pub frames_skipped: u64,
    pub avg_frame_us: f32,
    pub max_frame_us: u64,
    pub active_windows: usize,
    pub capture_mode: Option<CaptureMode>,
    pub target_fps: u32,
}

impl Default for GlassMetrics {
    fn default() -> Self {
        Self {
            frames_rendered: 0,
            frames_skipped: 0,
            avg_frame_us: 0.0,
            max_frame_us: 0,
            active_windows: 0,
            capture_mode: None,
            target_fps: 0,
        }
    }
}

/// Rolling EMA frame-time and skip-rate accumulator.
#[derive(Debug, Default)]
pub struct MetricsCollector {
    metrics: GlassMetrics,
}

impl MetricsCollector {
    /// Records one presented frame with its CPU/GPU submission duration in microseconds.
    pub fn record_rendered(&mut self, frame_us: u64) {
        self.metrics.frames_rendered = self.metrics.frames_rendered.saturating_add(1);
        self.metrics.max_frame_us = self.metrics.max_frame_us.max(frame_us);
        let f = frame_us as f32;
        if self.metrics.frames_rendered == 1 {
            self.metrics.avg_frame_us = f;
        } else {
            self.metrics.avg_frame_us += (f - self.metrics.avg_frame_us) * 0.15;
        }
    }

    /// Records a tick skipped due to idle desktop, occlusion, or hidden state.
    pub fn record_skipped(&mut self) {
        self.metrics.frames_skipped = self.metrics.frames_skipped.saturating_add(1);
    }

    /// Updates engine-level active window count, capture mode, and target FPS.
    pub fn update_state(
        &mut self,
        active_windows: usize,
        capture_mode: Option<CaptureMode>,
        target_fps: u32,
    ) {
        self.metrics.active_windows = active_windows;
        self.metrics.capture_mode = capture_mode;
        self.metrics.target_fps = target_fps;
    }

    /// Returns a copy of the current [`GlassMetrics`] snapshot.
    #[must_use]
    pub fn snapshot(&self) -> GlassMetrics {
        self.metrics
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn metrics_collector_tracks_ema_max_and_skips() {
        let mut c = MetricsCollector::default();
        c.record_rendered(1000);
        c.record_rendered(2000);
        c.record_skipped();
        c.record_skipped();
        c.update_state(2, Some(CaptureMode::Session), 60);

        let s = c.snapshot();
        assert_eq!(s.frames_rendered, 2);
        assert_eq!(s.frames_skipped, 2);
        assert_eq!(s.max_frame_us, 2000);
        assert!((s.avg_frame_us - 1150.0).abs() < 1.0);
        assert_eq!(s.active_windows, 2);
        assert_eq!(s.capture_mode, Some(CaptureMode::Session));
        assert_eq!(s.target_fps, 60);
    }
}
