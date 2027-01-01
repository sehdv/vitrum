//! The worker's record of a window, for tests that drive one part of the worker.

use super::*;

/// A shown window that has lost its renderer after `frame_counter` frames.
pub(super) fn window_without_renderer(frame_counter: u64) -> ManagedWindow {
    ManagedWindow {
        renderer: None,
        options: GlassOptions::default(),
        liquid: LiquidParams::default(),
        effects: GlassEffects::default(),
        sense: Sense::default(),
        effect_clock: EffectClock::default(),
        source: None,
        lenses: [None; MAX_LENSES],
        tracker: BackdropTracker::default(),
        monitor: MonitorTracker::default(),
        recovery: RecoveryBackoff::default(),
        next_recovery_at: None,
        waiting_since: None,
        status: WindowStatus::Running,
        failed_as: WindowStatus::Recovering,
        had_glass: false,
        last_render: Instant::now(),
        frame_counter,
        settled: true,
        last_pacing: None,
        was_rendered: true,
        sent: Vec::new(),
        sent_effects: Vec::new(),
    }
}
