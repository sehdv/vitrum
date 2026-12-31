//! Thread-safe multi-window `GlassEngine` runtime with automatic visibility/occlusion
//! skipping, AC/battery FPS pacing, and smoothed backdrop luminance tracking.

use std::collections::HashMap;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, RwLock};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crate::effects::GlassEffects;
use crate::lens::LensSpec;
use crate::liquid::LiquidParams;
use crate::look::{GlassPreset, LookParams};
use crate::luma::{BackdropReading, BackdropTracker};
use crate::metrics::{GlassMetrics, MetricsCollector, WindowStatus};
use crate::monitor::{MonitorTracker, query_window_monitor};
use crate::power::{PowerPolicy, PowerSource, query_power_source};
use crate::recovery::{RecoveryBackoff, detect_sleep_resume, is_recoverable_error};
use crate::renderer::{GlassOptions, GlassRenderer};
use crate::transition::LookTransition;
use crate::types::{CaptureConfig, CaptureError, CaptureMode, Hwnd};
use crate::vibrancy::apply_vibrancy;
use crate::visibility::inspect_window_visibility;

/// How long a renderer may go without a captured frame before it is rebuilt.
const FIRST_FRAME_LIMIT: Duration = Duration::from_secs(3);

/// Whether `err` only says that no frame has come yet, and it is too early to give up.
fn keep_waiting(err: &CaptureError, waited: Duration) -> bool {
    matches!(err, CaptureError::Timeout) && waited < FIRST_FRAME_LIMIT
}

enum EngineCmd {
    Attach {
        hwnd: Hwnd,
        options: GlassOptions,
    },
    Detach(Hwnd),
    SetGlobalLook(LookParams),
    TransitionGlobalLook(LookParams),
    SetVibrancy(f32),
    SetWindowOptions {
        hwnd: Hwnd,
        options: GlassOptions,
    },
    SetLens {
        hwnd: Hwnd,
        slot: usize,
        spec: Option<LensSpec>,
    },
    SetLensSnapped {
        hwnd: Hwnd,
        slot: usize,
        spec: Option<LensSpec>,
    },
    SetCursor {
        hwnd: Hwnd,
        cursor_px: Option<[f32; 2]>,
    },
    SetLiquid {
        hwnd: Hwnd,
        liquid: LiquidParams,
    },
    SetEffects {
        hwnd: Hwnd,
        effects: GlassEffects,
    },
    Shutdown,
}

#[derive(Default)]
struct SharedSnapshot {
    metrics: GlassMetrics,
    statuses: HashMap<Hwnd, WindowStatus>,
    readings: HashMap<Hwnd, BackdropReading>,
}

/// Top-level thread-safe Vitrum glass engine managing one or more attached windows.
pub struct GlassEngine {
    tx: Sender<EngineCmd>,
    shared: Arc<RwLock<SharedSnapshot>>,
    worker: Option<JoinHandle<()>>,
}

impl Default for GlassEngine {
    fn default() -> Self {
        Self::start(PowerPolicy::default())
    }
}

impl GlassEngine {
    /// Starts the background Vitrum glass engine worker with the given [`PowerPolicy`].
    #[must_use]
    pub fn start(policy: PowerPolicy) -> Self {
        let (tx, rx) = mpsc::channel();
        let shared = Arc::new(RwLock::new(SharedSnapshot::default()));
        let shared_worker = Arc::clone(&shared);

        let worker = thread::Builder::new()
            .name("vitrum-engine".to_string())
            .spawn(move || run_worker(rx, shared_worker, policy))
            .expect("spawn vitrum-engine worker thread");

        Self {
            tx,
            shared,
            worker: Some(worker),
        }
    }

    /// Attaches live liquid/frosted glass behind `hwnd`.
    pub fn attach(&self, hwnd: Hwnd, options: GlassOptions) {
        let _ = self.tx.send(EngineCmd::Attach { hwnd, options });
    }

    /// Detaches glass from `hwnd` and releases its DirectComposition lower target.
    pub fn detach(&self, hwnd: Hwnd) {
        let _ = self.tx.send(EngineCmd::Detach(hwnd));
    }

    /// Updates [`LookParams`] for all attached windows and sets the default for future windows.
    pub fn set_look(&self, look: LookParams) {
        let _ = self.tx.send(EngineCmd::SetGlobalLook(look));
    }

    /// Applies a curated [`GlassPreset`] to all attached windows.
    pub fn set_preset(&self, preset: GlassPreset) {
        self.set_look(LookParams::from_preset(preset));
    }

    /// Smoothly transitions all attached windows toward `look` via a critically-damped spring.
    pub fn transition_look(&self, look: LookParams) {
        let _ = self.tx.send(EngineCmd::TransitionGlobalLook(look));
    }

    /// Smoothly transitions all attached windows toward a curated [`GlassPreset`].
    pub fn transition_preset(&self, preset: GlassPreset) {
        self.transition_look(LookParams::from_preset(preset));
    }

    /// Sets wallpaper-adaptive vibrant tint strength (`0.0` = off, `1.0` = strong).
    pub fn set_vibrancy(&self, strength: f32) {
        let _ = self.tx.send(EngineCmd::SetVibrancy(strength));
    }

    /// Updates full [`GlassOptions`] for a specific attached window.
    pub fn set_window_options(&self, hwnd: Hwnd, options: GlassOptions) {
        let _ = self.tx.send(EngineCmd::SetWindowOptions { hwnd, options });
    }

    /// Sets or fades out a dynamic refractive glass lens on `hwnd`.
    pub fn set_lens(&self, hwnd: Hwnd, slot: usize, spec: Option<LensSpec>) {
        let _ = self.tx.send(EngineCmd::SetLens { hwnd, slot, spec });
    }

    /// Snaps a dynamic refractive lens (`slot` in `0..MAX_LENSES`) immediately without spring lag.
    pub fn set_lens_snapped(&self, hwnd: Hwnd, slot: usize, spec: Option<LensSpec>) {
        let _ = self.tx.send(EngineCmd::SetLensSnapped { hwnd, slot, spec });
    }

    /// Updates window-local cursor coordinates (in physical pixels) for interactive rim sheen.
    pub fn set_cursor(&self, hwnd: Hwnd, cursor_px: Option<[f32; 2]>) {
        let _ = self.tx.send(EngineCmd::SetCursor { hwnd, cursor_px });
    }

    /// Sets the liquid glass values of `hwnd`, kept until it is detached.
    pub fn set_liquid(&self, hwnd: Hwnd, liquid: LiquidParams) {
        let _ = self.tx.send(EngineCmd::SetLiquid { hwnd, liquid });
    }

    /// Sets the effects of `hwnd`, kept until it is detached.
    pub fn set_effects(&self, hwnd: Hwnd, effects: GlassEffects) {
        let _ = self.tx.send(EngineCmd::SetEffects { hwnd, effects });
    }

    /// Returns the latest smoothed backdrop reading (luminance, dominant RGB, light/dark UI hint).
    #[must_use]
    pub fn backdrop_reading(&self, hwnd: Hwnd) -> BackdropReading {
        self.shared
            .read()
            .ok()
            .and_then(|s| s.readings.get(&hwnd).copied())
            .unwrap_or_default()
    }

    /// Returns the current lifecycle status for `hwnd`, if attached.
    #[must_use]
    pub fn status(&self, hwnd: Hwnd) -> Option<WindowStatus> {
        self.shared
            .read()
            .ok()
            .and_then(|s| s.statuses.get(&hwnd).copied())
    }

    /// Returns a snapshot of engine-wide performance and cost-control telemetry.
    #[must_use]
    pub fn metrics(&self) -> GlassMetrics {
        self.shared.read().map(|s| s.metrics).unwrap_or_default()
    }
}

impl Drop for GlassEngine {
    fn drop(&mut self) {
        let _ = self.tx.send(EngineCmd::Shutdown);
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }
}

struct ManagedWindow {
    renderer: Option<GlassRenderer>,
    options: GlassOptions,
    liquid: LiquidParams,
    effects: GlassEffects,
    tracker: BackdropTracker,
    monitor: MonitorTracker,
    recovery: RecoveryBackoff,
    next_recovery_at: Option<Instant>,
    /// Since when the renderer has been asked without giving a result.
    waiting_since: Option<Instant>,
    status: WindowStatus,
    last_render: Instant,
    frame_counter: u64,
    last_pacing: Option<Duration>,
    was_rendered: bool,
}

fn run_worker(rx: Receiver<EngineCmd>, shared: Arc<RwLock<SharedSnapshot>>, policy: PowerPolicy) {
    let mut windows: HashMap<Hwnd, ManagedWindow> = HashMap::new();
    let mut global_look: Option<LookParams> = None;
    let mut look_transition = LookTransition::new(LookParams::default());
    let mut vibrancy_strength: f32 = 0.0;
    let mut metrics = MetricsCollector::default();
    let mut power = query_power_source();
    let mut last_power_check = Instant::now();
    let mut last_step = Instant::now();

    loop {
        let sleep_dur = compute_worker_sleep(&windows, look_transition.is_active(), policy, power);
        let loop_started = Instant::now();
        match rx.recv_timeout(sleep_dur) {
            Ok(cmd) => {
                if !handle_cmd(
                    cmd,
                    &mut windows,
                    &mut global_look,
                    &mut look_transition,
                    &mut vibrancy_strength,
                    &shared,
                ) {
                    break;
                }
                while let Ok(more) = rx.try_recv() {
                    if !handle_cmd(
                        more,
                        &mut windows,
                        &mut global_look,
                        &mut look_transition,
                        &mut vibrancy_strength,
                        &shared,
                    ) {
                        return;
                    }
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }

        if detect_sleep_resume(loop_started.elapsed(), sleep_dur) {
            log::info!(
                "vitrum detected sleep/suspend wake gap; scheduling capture & dcomp re-attach"
            );
            for win in windows.values_mut() {
                win.renderer = None;
                win.recovery.reset();
                win.next_recovery_at = Some(Instant::now());
                win.last_pacing = None;
                win.was_rendered = false;
                win.status = WindowStatus::Recovering;
            }
        }

        let dt = last_step.elapsed().as_secs_f32();
        last_step = Instant::now();
        if look_transition.is_active() {
            look_transition.step(dt);
            let cur_look = look_transition.current();
            global_look = Some(cur_look);
            for win in windows.values_mut() {
                win.options.look = cur_look;
                let effective = apply_vibrancy(cur_look, win.tracker.reading(), vibrancy_strength);
                if let Some(renderer) = win.renderer.as_mut() {
                    renderer.set_look(effective);
                }
            }
        }

        if last_power_check.elapsed() >= Duration::from_secs(2) {
            power = query_power_source();
            last_power_check = Instant::now();
        }

        let mut destroyed = Vec::new();
        let mut active_mode: Option<CaptureMode> = None;
        let mut max_fps = 0u32;

        for (&hwnd, win) in &mut windows {
            let vis = inspect_window_visibility(hwnd);
            if !vis.is_rendered() {
                win.was_rendered = false;
                if vis == crate::visibility::WindowVisibility::Destroyed {
                    destroyed.push(hwnd);
                } else {
                    if win.status == WindowStatus::Running
                        && let Some(renderer) = win.renderer.as_ref()
                    {
                        renderer.trim_vram();
                    }
                    win.status = WindowStatus::Paused(vis);
                    metrics.record_skipped();
                }
                continue;
            }

            let became_visible = !win.was_rendered;
            win.was_rendered = true;
            // Time spent hidden does not count as waiting.
            if became_visible {
                win.waiting_since = None;
            }
            if became_visible && let Some(renderer) = win.renderer.as_mut() {
                let _ = renderer.sync_exclusions();
            }

            if let Some(mon) = query_window_monitor(hwnd)
                && win.monitor.update(mon)
            {
                // Drop the existing DirectComposition lower target before re-attaching.
                win.renderer = None;
                match attach_renderer(hwnd, win.options, win.liquid, win.effects) {
                    Ok(reattached) => {
                        win.renderer = Some(reattached);
                        win.waiting_since = None;
                        win.last_pacing = None;
                    }
                    Err(_) => {
                        let delay = win.recovery.next_delay_capped(Duration::from_secs(3));
                        win.next_recovery_at = Some(Instant::now() + delay);
                        win.status = WindowStatus::Recovering;
                        continue;
                    }
                }
            }

            if let Some(retry_at) = win.next_recovery_at {
                if Instant::now() < retry_at {
                    metrics.record_skipped();
                    continue;
                }
                // Drop any previous renderer so its DirectComposition target is freed first.
                win.renderer = None;
                match attach_renderer(hwnd, win.options, win.liquid, win.effects) {
                    Ok(reattached) => {
                        #[cfg(test)]
                        tests::count_rebuild(hwnd);
                        win.renderer = Some(reattached);
                        win.waiting_since = None;
                        win.recovery.reset();
                        win.next_recovery_at = None;
                        win.last_pacing = None;
                        win.status = WindowStatus::Running;
                    }
                    Err(_) => {
                        let delay = win.recovery.next_delay_capped(Duration::from_secs(3));
                        win.next_recovery_at = Some(Instant::now() + delay);
                        win.status = WindowStatus::Recovering;
                        continue;
                    }
                }
            }

            if win
                .renderer
                .as_ref()
                .is_some_and(GlassRenderer::is_capture_closed)
            {
                log::info!(
                    "vitrum capture item closed for {hwnd:?}; scheduling immediate re-attach"
                );
                win.renderer = None;
                win.recovery.reset();
                win.next_recovery_at = Some(Instant::now());
                win.last_pacing = None;
                win.was_rendered = false;
                win.status = WindowStatus::Recovering;
                continue;
            }

            if win.renderer.is_none() {
                metrics.record_skipped();
                continue;
            }
            active_mode = active_mode.or_else(|| win.renderer.as_ref().map(GlassRenderer::mode));
            let animating = win
                .renderer
                .as_ref()
                .is_some_and(GlassRenderer::is_animating)
                || look_transition.is_active();
            let fps = policy.target_fps(vis, power, animating);
            max_fps = max_fps.max(fps);
            let Some(interval) = policy.frame_interval(vis, power, animating) else {
                win.status = WindowStatus::Paused(vis);
                metrics.record_skipped();
                continue;
            };

            if win.last_pacing != Some(interval) {
                if let Some(renderer) = win.renderer.as_ref() {
                    let _ = renderer.set_min_update_interval(interval);
                }
                win.last_pacing = Some(interval);
            }

            if win.last_render.elapsed() < interval && !animating {
                continue;
            }

            let t0 = Instant::now();
            let renderer = win.renderer.as_mut().expect("checked Some above");
            #[cfg(not(test))]
            let starved = None;
            #[cfg(test)]
            let starved = tests::starve(hwnd);
            // No wait: a window without a frame must not hold up the others.
            let render_res =
                starved.map_or_else(|| renderer.render_frame(Some(Duration::ZERO)), Err);
            if render_res.is_ok() {
                win.waiting_since = None;
            }
            match render_res {
                Ok(true) => {
                    let us = t0.elapsed().as_micros() as u64;
                    metrics.record_rendered(us);
                    win.recovery.reset();
                    win.status = WindowStatus::Running;
                    win.last_render = Instant::now();
                    win.frame_counter = win.frame_counter.saturating_add(1);
                    active_mode = win.renderer.as_ref().map(GlassRenderer::mode);

                    // Sample 64-byte backdrop luma on first frame and every 8th frame thereafter.
                    if (win.frame_counter == 1 || win.frame_counter.is_multiple_of(8))
                        && let Some(sample) = win
                            .renderer
                            .as_ref()
                            .and_then(GlassRenderer::sample_tiny_backdrop_bgra)
                    {
                        let reading = win.tracker.ingest_bgra(&sample);
                        if let Some(renderer) = win.renderer.as_mut() {
                            renderer.set_backdrop_luma(reading.luma);
                        }
                        if vibrancy_strength > 0.001 {
                            let effective =
                                apply_vibrancy(win.options.look, reading, vibrancy_strength);
                            if let Some(renderer) = win.renderer.as_mut() {
                                renderer.set_look(effective);
                            }
                        }
                    }
                }
                Ok(false) => {
                    win.status = WindowStatus::Running;
                    active_mode = win.renderer.as_ref().map(GlassRenderer::mode);
                    metrics.record_skipped();
                }
                // No frame yet: keep the renderer and ask again next turn.
                Err(err) if keep_waiting(&err, win.waiting_since.get_or_insert(t0).elapsed()) => {
                    if matches!(win.status, WindowStatus::Paused(_)) {
                        win.status = WindowStatus::Recovering;
                    }
                    metrics.record_skipped();
                }
                Err(err) => {
                    log::warn!("vitrum render_frame error for {hwnd:?}: {err}");
                    win.renderer = None;
                    win.last_pacing = None;
                    let delay = win.recovery.next_delay_capped(Duration::from_secs(3));
                    win.next_recovery_at = Some(Instant::now() + delay);
                    win.status = WindowStatus::Recovering;
                }
            }
        }

        for hwnd in destroyed {
            if let Some(removed) = windows.remove(&hwnd)
                && removed.status == WindowStatus::Fallback
                && let Ok(mut snap) = shared.write()
            {
                snap.statuses.insert(hwnd, WindowStatus::Fallback);
            }
        }

        metrics.update_state(windows.len(), active_mode, max_fps);
        publish_snapshot(&shared, &windows, metrics.snapshot());
    }
}

/// The one way to build a window's renderer, so that none starts without its liquid values
/// and effects.
fn attach_renderer(
    hwnd: Hwnd,
    options: GlassOptions,
    liquid: LiquidParams,
    effects: GlassEffects,
) -> Result<GlassRenderer, CaptureError> {
    let mut renderer = GlassRenderer::attach(hwnd, CaptureConfig::default(), options)?;
    renderer.set_liquid(liquid);
    renderer.set_effects(effects);
    Ok(renderer)
}

fn handle_cmd(
    cmd: EngineCmd,
    windows: &mut HashMap<Hwnd, ManagedWindow>,
    global_look: &mut Option<LookParams>,
    look_transition: &mut LookTransition,
    vibrancy_strength: &mut f32,
    shared: &Arc<RwLock<SharedSnapshot>>,
) -> bool {
    match cmd {
        EngineCmd::Attach { hwnd, mut options } => {
            // Drop any existing GlassRenderer (and its DirectComposition lower target) first.
            let (liquid, effects) = windows
                .remove(&hwnd)
                .map_or_else(Default::default, |w| (w.liquid, w.effects));
            if let Some(look) = *global_look {
                options.look = look;
            }
            let vis = inspect_window_visibility(hwnd);
            // Defer WGC attach until the window is actually shown so Windows 11's
            // IDisplayGraphicsCaptureSession::SetWindowExclusionList sees a live visible window.
            if vis != crate::visibility::WindowVisibility::Destroyed && !vis.is_rendered() {
                windows.insert(
                    hwnd,
                    ManagedWindow {
                        renderer: None,
                        options,
                        liquid,
                        effects,
                        tracker: BackdropTracker::default(),
                        monitor: MonitorTracker::new(query_window_monitor(hwnd)),
                        recovery: RecoveryBackoff::default(),
                        next_recovery_at: Some(Instant::now()),
                        waiting_since: None,
                        status: WindowStatus::Paused(vis),
                        last_render: Instant::now() - Duration::from_secs(1),
                        frame_counter: 0,
                        last_pacing: None,
                        was_rendered: false,
                    },
                );
                return true;
            }
            match attach_renderer(hwnd, options, liquid, effects) {
                Ok(renderer) => {
                    windows.insert(
                        hwnd,
                        ManagedWindow {
                            renderer: Some(renderer),
                            options,
                            liquid,
                            effects,
                            tracker: BackdropTracker::default(),
                            monitor: MonitorTracker::new(query_window_monitor(hwnd)),
                            recovery: RecoveryBackoff::default(),
                            next_recovery_at: None,
                            waiting_since: None,
                            status: WindowStatus::Running,
                            last_render: Instant::now() - Duration::from_secs(1),
                            frame_counter: 0,
                            last_pacing: None,
                            was_rendered: true,
                        },
                    );
                }
                Err(err) => {
                    log::warn!("vitrum attach failed for {hwnd:?}: {err}");
                    if is_recoverable_error(&err)
                        && inspect_window_visibility(hwnd)
                            != crate::visibility::WindowVisibility::Destroyed
                    {
                        let mut recovery = RecoveryBackoff::default();
                        let delay = recovery.next_delay_capped(Duration::from_secs(3));
                        windows.insert(
                            hwnd,
                            ManagedWindow {
                                renderer: None,
                                options,
                                liquid,
                                effects,
                                tracker: BackdropTracker::default(),
                                monitor: MonitorTracker::new(query_window_monitor(hwnd)),
                                recovery,
                                next_recovery_at: Some(Instant::now() + delay),
                                waiting_since: None,
                                status: WindowStatus::Recovering,
                                last_render: Instant::now() - Duration::from_secs(1),
                                frame_counter: 0,
                                last_pacing: None,
                                was_rendered: false,
                            },
                        );
                    } else if let Ok(mut snap) = shared.write() {
                        snap.statuses.insert(hwnd, WindowStatus::Fallback);
                    }
                }
            }
            true
        }
        EngineCmd::Detach(hwnd) => {
            windows.remove(&hwnd);
            if let Ok(mut snap) = shared.write() {
                snap.statuses.remove(&hwnd);
                snap.readings.remove(&hwnd);
            }
            true
        }
        EngineCmd::SetGlobalLook(look) => {
            *global_look = Some(look);
            *look_transition = LookTransition::new(look);
            for win in windows.values_mut() {
                win.options.look = look;
                let effective = apply_vibrancy(look, win.tracker.reading(), *vibrancy_strength);
                if let Some(renderer) = win.renderer.as_mut() {
                    renderer.set_look(effective);
                }
            }
            true
        }
        EngineCmd::TransitionGlobalLook(look) => {
            if global_look.is_none() {
                *look_transition = LookTransition::new(LookParams::default());
            }
            look_transition.transition_to(look);
            true
        }
        EngineCmd::SetVibrancy(strength) => {
            *vibrancy_strength = if strength.is_finite() {
                strength.clamp(0.0, 1.0)
            } else {
                0.0
            };
            for win in windows.values_mut() {
                let effective =
                    apply_vibrancy(win.options.look, win.tracker.reading(), *vibrancy_strength);
                if let Some(renderer) = win.renderer.as_mut() {
                    renderer.set_look(effective);
                }
            }
            true
        }
        EngineCmd::SetWindowOptions { hwnd, options } => {
            if let Some(win) = windows.get_mut(&hwnd) {
                win.options = options;
                let effective =
                    apply_vibrancy(options.look, win.tracker.reading(), *vibrancy_strength);
                let mut opts = options;
                opts.look = effective;
                if let Some(renderer) = win.renderer.as_mut() {
                    renderer.set_options(opts);
                }
            }
            true
        }
        EngineCmd::SetLens { hwnd, slot, spec } => {
            if let Some(win) = windows.get_mut(&hwnd)
                && let Some(renderer) = win.renderer.as_mut()
            {
                renderer.set_lens(slot, spec);
            }
            true
        }
        EngineCmd::SetLensSnapped { hwnd, slot, spec } => {
            if let Some(win) = windows.get_mut(&hwnd)
                && let Some(renderer) = win.renderer.as_mut()
            {
                renderer.set_lens_snapped(slot, spec);
            }
            true
        }
        EngineCmd::SetCursor { hwnd, cursor_px } => {
            if let Some(win) = windows.get_mut(&hwnd)
                && let Some(renderer) = win.renderer.as_mut()
            {
                renderer.set_cursor(cursor_px);
            }
            true
        }
        EngineCmd::SetLiquid { hwnd, liquid } => {
            if let Some(win) = windows.get_mut(&hwnd) {
                win.liquid = liquid;
                if let Some(renderer) = win.renderer.as_mut() {
                    renderer.set_liquid(liquid);
                }
            }
            true
        }
        EngineCmd::SetEffects { hwnd, effects } => {
            if let Some(win) = windows.get_mut(&hwnd) {
                win.effects = effects;
                if let Some(renderer) = win.renderer.as_mut() {
                    renderer.set_effects(effects);
                }
            }
            true
        }
        EngineCmd::Shutdown => false,
    }
}

fn compute_worker_sleep(
    windows: &HashMap<Hwnd, ManagedWindow>,
    transitioning: bool,
    policy: PowerPolicy,
    power: PowerSource,
) -> Duration {
    if windows.is_empty() {
        return Duration::from_millis(50);
    }
    let any_anim = transitioning
        || windows
            .values()
            .any(|w| w.renderer.as_ref().is_some_and(GlassRenderer::is_animating));
    if any_anim {
        return Duration::from_millis(8);
    }
    let min_interval = policy
        .frame_interval(
            crate::visibility::WindowVisibility::VisibleForeground,
            power,
            false,
        )
        .unwrap_or(Duration::from_millis(33));
    min_interval.min(Duration::from_millis(33))
}

fn publish_snapshot(
    shared: &Arc<RwLock<SharedSnapshot>>,
    windows: &HashMap<Hwnd, ManagedWindow>,
    metrics: GlassMetrics,
) {
    if let Ok(mut snap) = shared.write() {
        snap.metrics = metrics;
        snap.statuses
            .retain(|k, v| windows.contains_key(k) || *v == WindowStatus::Fallback);
        snap.readings.retain(|k, _| windows.contains_key(k));
        for (&hwnd, win) in windows {
            snap.statuses.insert(hwnd, win.status);
            snap.readings.insert(hwnd, win.tracker.reading());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicIsize, AtomicU32, Ordering::SeqCst};

    /// The window whose renderer is never asked and always times out (0 = none).
    pub(super) static STARVED: AtomicIsize = AtomicIsize::new(0);
    pub(super) static ASKS: AtomicU32 = AtomicU32::new(0);
    pub(super) static REBUILDS: AtomicU32 = AtomicU32::new(0);
    /// Held by every test that sets the switch above.
    pub(super) static SWITCH: std::sync::Mutex<()> = std::sync::Mutex::new(());

    pub(super) fn starve(hwnd: Hwnd) -> Option<CaptureError> {
        (STARVED.load(SeqCst) == hwnd.0).then(|| {
            ASKS.fetch_add(1, SeqCst);
            CaptureError::Timeout
        })
    }

    pub(super) fn count_rebuild(hwnd: Hwnd) {
        if STARVED.load(SeqCst) == hwnd.0 {
            REBUILDS.fetch_add(1, SeqCst);
        }
    }

    #[test]
    fn only_a_timeout_younger_than_the_limit_keeps_the_renderer() {
        let errors = [
            (CaptureError::Timeout, true),
            (CaptureError::EmptyRegion, false),
            (CaptureError::Unsupported("x"), false),
            (CaptureError::win("x", windows_core::Error::empty()), false),
        ];
        for (ms, early) in [
            (0, true),
            (20, true),
            (2999, true),
            (3000, false),
            (10_000, false),
        ] {
            for (err, is_timeout) in &errors {
                assert_eq!(
                    keep_waiting(err, Duration::from_millis(ms)),
                    early && *is_timeout,
                    "{err} after {ms} ms"
                );
            }
        }
    }

    fn wait_until(limit: Duration, mut done: impl FnMut() -> bool) -> bool {
        let start = Instant::now();
        while !done() {
            if start.elapsed() > limit {
                return false;
            }
            thread::sleep(Duration::from_millis(5));
        }
        true
    }

    // One test for all three scenes: they share the switch above.
    #[test]
    fn loop_waits_for_a_first_frame_before_it_rebuilds() {
        let _switch = SWITCH
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        use windows::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, SW_HIDE, SW_SHOWNOACTIVATE, ShowWindow,
            WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
            WS_VISIBLE,
        };
        use windows_core::w;

        // SAFETY: A system window class needs no registration; valid parameters.
        let win = unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST,
                w!("STATIC"),
                w!("vitrum-first-frame"),
                WS_POPUP | WS_VISIBLE,
                400,
                300,
                120,
                80,
                None,
                None,
                None,
                None,
            )
        }
        .expect("create test HWND");
        let hwnd = Hwnd::new(win.0 as isize).expect("non-null HWND");

        // An engine with the window starved, returned once the loop has asked for a frame.
        let starved_engine = || {
            STARVED.store(hwnd.0, SeqCst);
            ASKS.store(0, SeqCst);
            REBUILDS.store(0, SeqCst);
            let engine = GlassEngine::default();
            engine.attach(hwnd, GlassOptions::default());
            wait_until(Duration::from_secs(20), || ASKS.load(SeqCst) > 0).then_some(engine)
        };

        // 1 s: same renderer, paced asks. 3 s: exactly one new renderer.
        // Without WGC (headless runner) nothing is ever asked: skip.
        let Some(engine) = starved_engine() else {
            return;
        };
        let asked = Instant::now();
        thread::sleep(Duration::from_secs(1));
        let asks = ASKS.load(SeqCst);
        assert_eq!(REBUILDS.load(SeqCst), 0, "rebuilt within 1 s");
        let span = asked.elapsed();
        // Only spinning is a fault here; a loaded machine may manage very few turns.
        assert!(
            asks >= 1 && f64::from(asks) <= 260.0 * span.as_secs_f64(),
            "{asks} turns in {span:?}"
        );
        assert_eq!(engine.status(hwnd), Some(WindowStatus::Running));
        assert_eq!(engine.metrics().frames_rendered, 0);
        assert!(wait_until(Duration::from_secs(8), || REBUILDS.load(SeqCst) > 0));
        assert!(asked.elapsed() >= Duration::from_millis(2900));
        thread::sleep(Duration::from_secs(1));
        assert_eq!(REBUILDS.load(SeqCst), 1);
        engine.detach(hwnd);
        assert!(wait_until(Duration::from_secs(2), || engine
            .status(hwnd)
            .is_none()));
        drop(engine);

        // A frame that comes after 1 s is drawn by the same renderer.
        let engine = starved_engine().expect("WGC worked above");
        thread::sleep(Duration::from_secs(1));
        STARVED.store(0, SeqCst);
        assert!(wait_until(Duration::from_secs(20), || {
            engine.metrics().frames_rendered > 0
        }));
        assert_eq!(engine.status(hwnd), Some(WindowStatus::Running));
        drop(engine);

        // Hidden for longer than the limit, then shown: not Paused, and hidden time is free.
        let engine = starved_engine().expect("WGC worked above");
        // SAFETY: Our own live window, on its own thread.
        let _ = unsafe { ShowWindow(win, SW_HIDE) };
        assert!(wait_until(Duration::from_secs(20), || {
            matches!(engine.status(hwnd), Some(WindowStatus::Paused(_)))
        }));
        thread::sleep(Duration::from_millis(3200));
        // SAFETY: As above.
        let _ = unsafe { ShowWindow(win, SW_SHOWNOACTIVATE) };
        assert!(wait_until(Duration::from_secs(20), || {
            engine.status(hwnd) == Some(WindowStatus::Recovering)
        }));
        thread::sleep(Duration::from_secs(1));
        assert_eq!(REBUILDS.load(SeqCst), 0, "hidden time was counted");
        let stopping = Instant::now();
        drop(engine);
        // 2 s: far under the 3 s a stop that waited out the limit would take, with room
        // for renderer teardown on a slow CI machine.
        assert!(stopping.elapsed() < Duration::from_secs(2));
        STARVED.store(0, SeqCst);
        // SAFETY: Owned test window.
        let _ = unsafe { DestroyWindow(win) };
    }

    #[test]
    fn engine_starts_handles_invalid_hwnd_gracefully_and_shuts_down_cleanly() {
        let engine = GlassEngine::default();
        let bogus = Hwnd::new(0x7FFF_0009).expect("non-zero");
        engine.attach(bogus, GlassOptions::default());
        std::thread::sleep(Duration::from_millis(80));
        // Invalid HWND falls back safely instead of panicking.
        let status = engine.status(bogus);
        assert!(matches!(status, Some(WindowStatus::Fallback) | None));
        engine.detach(bogus);
        drop(engine);
    }
    #[test]
    fn engine_reattach_drops_existing_dcomp_target_before_creating_new_one() {
        use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
        use windows::Win32::System::LibraryLoader::GetModuleHandleW;
        use windows::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DefWindowProcW, DestroyWindow, RegisterClassW, SW_SHOWNOACTIVATE,
            ShowWindow, WNDCLASSW, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW,
            WS_POPUP, WS_VISIBLE,
        };
        use windows_core::w;

        unsafe extern "system" fn test_wnd_proc(
            hwnd: HWND,
            msg: u32,
            wparam: WPARAM,
            lparam: LPARAM,
        ) -> LRESULT {
            // SAFETY: Forwards messages to DefWindowProcW.
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }

        struct OwnedWindow(HWND);
        impl Drop for OwnedWindow {
            fn drop(&mut self) {
                if !self.0.0.is_null() {
                    // SAFETY: Owned test window handle.
                    let _ = unsafe { DestroyWindow(self.0) };
                }
            }
        }

        // SAFETY: Current executable module handle.
        let hinstance = unsafe { GetModuleHandleW(None) }.expect("module handle");
        let class_name = w!("VitrumEngineReattachRegression");
        // SAFETY: Registering minimal test window class.
        unsafe {
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(test_wnd_proc),
                hInstance: hinstance.into(),
                lpszClassName: class_name,
                ..Default::default()
            });
        }
        // SAFETY: Creating a small DirectComposition host window.
        let win = OwnedWindow(
            unsafe {
                CreateWindowExW(
                    WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP,
                    class_name,
                    w!("vitrum-engine-reattach"),
                    WS_POPUP | WS_VISIBLE,
                    100,
                    100,
                    120,
                    80,
                    None,
                    None,
                    Some(hinstance.into()),
                    None,
                )
            }
            .expect("create test HWND"),
        );
        // SAFETY: Show without activating.
        unsafe {
            let _ = ShowWindow(win.0, SW_SHOWNOACTIVATE);
        }

        let hwnd = Hwnd::new(win.0.0 as isize).expect("non-null HWND");
        let mut windows = HashMap::new();
        let mut global_look = None;
        let mut look_transition = LookTransition::new(LookParams::default());
        let mut vibrancy = 0.0;
        let shared = Arc::new(RwLock::new(SharedSnapshot::default()));

        let opts_liquid = GlassOptions {
            look: LookParams::from_preset(GlassPreset::Liquid),
            ..Default::default()
        };
        handle_cmd(
            EngineCmd::Attach {
                hwnd,
                options: opts_liquid,
            },
            &mut windows,
            &mut global_look,
            &mut look_transition,
            &mut vibrancy,
            &shared,
        );

        // If WGC is unavailable on a headless CI runner, skip the live re-attach assertion.
        if !windows.contains_key(&hwnd) {
            return;
        }

        let opts_frosted = GlassOptions {
            look: LookParams::from_preset(GlassPreset::Frosted),
            ..Default::default()
        };
        handle_cmd(
            EngineCmd::Attach {
                hwnd,
                options: opts_frosted,
            },
            &mut windows,
            &mut global_look,
            &mut look_transition,
            &mut vibrancy,
            &shared,
        );

        let status = shared
            .read()
            .ok()
            .and_then(|s| s.statuses.get(&hwnd).copied());
        assert_ne!(
            status,
            Some(WindowStatus::Fallback),
            "re-attaching same HWND failed with DCOMPOSITION_ERROR_WINDOW_ALREADY_COMPOSED"
        );
        assert_eq!(
            windows
                .get(&hwnd)
                .expect("window still attached")
                .options
                .look,
            opts_frosted.look
        );
    }

    #[test]
    fn hidden_window_attach_is_deferred_until_shown() {
        use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
        use windows::Win32::System::LibraryLoader::GetModuleHandleW;
        use windows::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DefWindowProcW, DestroyWindow, RegisterClassW, WNDCLASSW,
            WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_POPUP,
        };
        use windows_core::w;

        unsafe extern "system" fn test_wnd_proc(
            hwnd: HWND,
            msg: u32,
            wparam: WPARAM,
            lparam: LPARAM,
        ) -> LRESULT {
            // SAFETY: Forwards messages to DefWindowProcW.
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }

        struct OwnedWindow(HWND);
        impl Drop for OwnedWindow {
            fn drop(&mut self) {
                if !self.0.0.is_null() {
                    // SAFETY: Owned test window handle.
                    let _ = unsafe { DestroyWindow(self.0) };
                }
            }
        }

        // SAFETY: Current executable module handle.
        let hinstance = unsafe { GetModuleHandleW(None) }.expect("module handle");
        let class_name = w!("VitrumDeferredAttachRegression");
        // SAFETY: Registering minimal test window class.
        unsafe {
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(test_wnd_proc),
                hInstance: hinstance.into(),
                lpszClassName: class_name,
                ..Default::default()
            });
        }
        // Create WITHOUT WS_VISIBLE (mimics GPUI open_window calling set_background_appearance before ShowWindow).
        // SAFETY: Valid Win32 parameters for test window creation.
        let win = OwnedWindow(
            unsafe {
                CreateWindowExW(
                    WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP,
                    class_name,
                    w!("vitrum-hidden-attach"),
                    WS_POPUP,
                    100,
                    100,
                    120,
                    80,
                    None,
                    None,
                    Some(hinstance.into()),
                    None,
                )
            }
            .expect("create hidden test HWND"),
        );
        let hwnd = Hwnd::new(win.0.0 as isize).expect("non-null HWND");
        let mut windows = HashMap::new();
        let mut global_look = None;
        let mut look_transition = LookTransition::new(LookParams::default());
        let mut vibrancy = 0.0;
        let shared = Arc::new(RwLock::new(SharedSnapshot::default()));

        handle_cmd(
            EngineCmd::Attach {
                hwnd,
                options: GlassOptions::default(),
            },
            &mut windows,
            &mut global_look,
            &mut look_transition,
            &mut vibrancy,
            &shared,
        );

        let managed = windows.get(&hwnd).expect("hidden window queued");
        assert!(managed.renderer.is_none());
        assert!(managed.next_recovery_at.is_some());
        assert_eq!(
            managed.status,
            WindowStatus::Paused(crate::visibility::WindowVisibility::Hidden)
        );
    }

    /// A small DirectComposition host window, destroyed on drop.
    struct LiquidWindow(windows::Win32::Foundation::HWND);

    impl LiquidWindow {
        fn new(visible: bool) -> Self {
            use windows::Win32::UI::WindowsAndMessaging::{
                CreateWindowExW, SW_SHOWNOACTIVATE, ShowWindow, WS_EX_NOACTIVATE,
                WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_POPUP,
            };
            // SAFETY: The system `STATIC` class needs no registration; no handle is passed in.
            let hwnd = unsafe {
                CreateWindowExW(
                    WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP,
                    windows_core::w!("STATIC"),
                    windows_core::w!("vitrum-engine-liquid"),
                    WS_POPUP,
                    100,
                    100,
                    120,
                    80,
                    None,
                    None,
                    None,
                    None,
                )
            }
            .expect("create test HWND");
            if visible {
                // SAFETY: Owned window, shown without activating.
                let _ = unsafe { ShowWindow(hwnd, SW_SHOWNOACTIVATE) };
            }
            Self(hwnd)
        }

        fn hwnd(&self) -> Hwnd {
            Hwnd::new(self.0.0 as isize).expect("non-null HWND")
        }
    }

    impl Drop for LiquidWindow {
        fn drop(&mut self) {
            // SAFETY: Owned test window handle.
            let _ = unsafe { windows::Win32::UI::WindowsAndMessaging::DestroyWindow(self.0) };
        }
    }

    fn liquid_with_presence(presence: f32) -> LiquidParams {
        LiquidParams {
            presence,
            merge_px: 12.0,
            ..Default::default()
        }
    }

    #[test]
    fn liquid_is_stored_per_window_and_survives_reattach() {
        for visible in [false, true] {
            let (win, other) = (LiquidWindow::new(visible), LiquidWindow::new(false));
            let (hwnd, other) = (win.hwnd(), other.hwnd());
            let mut windows = HashMap::new();
            let mut global_look = None;
            let mut look_transition = LookTransition::new(LookParams::default());
            let mut vibrancy = 0.0;
            let shared = Arc::new(RwLock::new(SharedSnapshot::default()));
            let mut send = |windows: &mut HashMap<Hwnd, ManagedWindow>, cmd| {
                assert!(handle_cmd(
                    cmd,
                    windows,
                    &mut global_look,
                    &mut look_transition,
                    &mut vibrancy,
                    &shared,
                ));
            };
            let attach = |hwnd| EngineCmd::Attach {
                hwnd,
                options: GlassOptions::default(),
            };
            let set = |hwnd, liquid| EngineCmd::SetLiquid { hwnd, liquid };

            // Unknown window: ignored, and nothing is remembered for a later attach.
            send(&mut windows, set(hwnd, liquid_with_presence(0.3)));
            assert!(windows.is_empty());
            send(&mut windows, attach(hwnd));
            send(&mut windows, attach(other));
            // Without WGC on a headless runner a visible window may not attach.
            if !windows.contains_key(&hwnd) {
                eprintln!("SKIP visible={visible}: capture unavailable");
                continue;
            }
            assert_eq!(windows[&hwnd].liquid, LiquidParams::default());

            for liquid in [liquid_with_presence(0.3), liquid_with_presence(0.0)] {
                let status = windows[&hwnd].status;
                send(&mut windows, set(hwnd, liquid));
                assert_eq!(windows[&hwnd].liquid, liquid);
                assert_eq!(windows[&hwnd].status, status);
                assert_eq!(windows[&hwnd].options, GlassOptions::default());
                assert_eq!(windows[&other].liquid, LiquidParams::default());

                send(&mut windows, attach(hwnd));
                assert_eq!(windows[&hwnd].liquid, liquid, "kept on re-attach");
            }

            send(&mut windows, EngineCmd::Detach(hwnd));
            send(&mut windows, attach(hwnd));
            assert_eq!(windows[&hwnd].liquid, LiquidParams::default());
        }
    }

    /// The renderer hides its values, so this draws one frame: from then on
    /// `set_liquid` animates exactly when the presence differs from the held one.
    #[test]
    fn attach_renderer_hands_liquid_to_the_new_renderer() {
        let win = LiquidWindow::new(true);
        for presence in [0.3, 0.0, 1.0] {
            let liquid = liquid_with_presence(presence);
            let Ok(mut renderer) = attach_renderer(
                win.hwnd(),
                GlassOptions::default(),
                liquid,
                GlassEffects::default(),
            ) else {
                eprintln!("SKIP presence={presence}: capture unavailable");
                return;
            };
            assert!(!renderer.is_animating(), "snapped before the first frame");
            let drawn = (0..50).any(|_| {
                matches!(
                    renderer.render_frame(Some(Duration::from_millis(100))),
                    Ok(true)
                )
            });
            if !drawn {
                eprintln!("SKIP presence={presence}: no frame arrived");
                return;
            }
            renderer.set_liquid(liquid);
            assert!(!renderer.is_animating(), "renderer lacks the value");
            renderer.set_liquid(liquid_with_presence((presence - 0.5).abs()));
            assert!(renderer.is_animating(), "probe cannot see a change");
        }
    }

    /// Draws the frame after which a renderer springs presence instead of snapping.
    fn draw_first_frame(renderer: &mut GlassRenderer) -> bool {
        (0..50).any(|_| {
            matches!(
                renderer.render_frame(Some(Duration::from_millis(100))),
                Ok(true)
            )
        })
    }

    #[test]
    fn set_liquid_and_reattach_reach_the_live_renderer() {
        let win = LiquidWindow::new(true);
        let hwnd = win.hwnd();
        let mut windows = HashMap::new();
        let mut global_look = None;
        let mut look_transition = LookTransition::new(LookParams::default());
        let mut vibrancy = 0.0;
        let shared = Arc::new(RwLock::new(SharedSnapshot::default()));
        let mut send = |windows: &mut HashMap<Hwnd, ManagedWindow>, cmd| {
            handle_cmd(
                cmd,
                windows,
                &mut global_look,
                &mut look_transition,
                &mut vibrancy,
                &shared,
            );
        };
        let attach = || EngineCmd::Attach {
            hwnd,
            options: GlassOptions::default(),
        };
        let set = |presence| EngineCmd::SetLiquid {
            hwnd,
            liquid: liquid_with_presence(presence),
        };

        send(&mut windows, attach());
        let live = |w: &mut HashMap<Hwnd, ManagedWindow>| {
            let renderer = w.get_mut(&hwnd)?.renderer.as_mut()?;
            draw_first_frame(renderer).then_some(())
        };
        if live(&mut windows).is_none() {
            eprintln!("SKIP: capture unavailable");
            return;
        }
        let animating = |w: &HashMap<Hwnd, ManagedWindow>| {
            w[&hwnd].renderer.as_ref().expect("live").is_animating()
        };
        send(&mut windows, set(0.3));
        assert!(animating(&windows), "live renderer did not get the value");

        send(&mut windows, attach());
        assert!(!animating(&windows), "new renderer snaps");
        if live(&mut windows).is_none() {
            eprintln!("SKIP: no frame after re-attach");
            return;
        }
        send(&mut windows, set(0.3));
        assert!(!animating(&windows), "re-attached renderer lacks the value");
        send(&mut windows, set(0.8));
        assert!(animating(&windows));
    }

    fn send(windows: &mut HashMap<Hwnd, ManagedWindow>, cmd: EngineCmd) {
        assert!(handle_cmd(
            cmd,
            windows,
            &mut None,
            &mut LookTransition::new(LookParams::default()),
            &mut 0.0,
            &Arc::default(),
        ));
    }

    fn attach_cmd(hwnd: Hwnd) -> EngineCmd {
        EngineCmd::Attach {
            hwnd,
            options: GlassOptions::default(),
        }
    }

    fn set_effects_cmd(hwnd: Hwnd, effects: GlassEffects) -> EngineCmd {
        EngineCmd::SetEffects { hwnd, effects }
    }

    #[test]
    fn effects_are_stored_raw_per_window_until_detach() {
        let hostile = GlassEffects {
            film: f32::NAN,
            film_nm: -1.0,
            film_variation: f32::INFINITY,
            caustics: 9.0,
            caustic_scale_px: 0.0,
            grain_motion: true,
            speed: f32::NEG_INFINITY,
        };
        // NaN is never equal to itself.
        let text = |e: GlassEffects| format!("{e:?}");
        for visible in [false, true] {
            let (win, other) = (LiquidWindow::new(visible), LiquidWindow::new(false));
            let (hwnd, other) = (win.hwnd(), other.hwnd());
            let mut windows = HashMap::new();

            send(&mut windows, set_effects_cmd(hwnd, GlassEffects::PEARL));
            assert!(windows.is_empty(), "unknown window");
            send(&mut windows, attach_cmd(hwnd));
            send(&mut windows, attach_cmd(other));
            if !windows.contains_key(&hwnd) {
                eprintln!("SKIP visible={visible}: capture unavailable");
                continue;
            }
            assert_eq!(windows[&hwnd].effects, GlassEffects::default());

            let liquid = liquid_with_presence(0.3);
            send(&mut windows, EngineCmd::SetLiquid { hwnd, liquid });
            for effects in [
                GlassEffects::PEARL,
                GlassEffects::POOL,
                hostile,
                GlassEffects::default(),
                GlassEffects::OIL_SLICK,
            ] {
                let status = windows[&hwnd].status;
                send(&mut windows, set_effects_cmd(hwnd, effects));
                assert_eq!(text(windows[&hwnd].effects), text(effects));
                assert_eq!(windows[&hwnd].status, status);
                assert_eq!(windows[&hwnd].options, GlassOptions::default());
                assert_eq!(windows[&hwnd].liquid, liquid);
                assert_eq!(windows[&other].effects, GlassEffects::default());

                send(&mut windows, attach_cmd(hwnd));
                assert_eq!(text(windows[&hwnd].effects), text(effects), "re-attach");
                assert_eq!(windows[&hwnd].liquid, liquid);
            }
            send(
                &mut windows,
                EngineCmd::SetLiquid {
                    hwnd,
                    liquid: LiquidParams::default(),
                },
            );
            assert_eq!(windows[&hwnd].effects, GlassEffects::OIL_SLICK);

            send(&mut windows, EngineCmd::Detach(hwnd));
            send(&mut windows, set_effects_cmd(hwnd, GlassEffects::PEARL));
            send(&mut windows, attach_cmd(hwnd));
            assert_eq!(windows[&hwnd].effects, GlassEffects::default());
        }
    }

    /// The renderer hides its values, but handing it the one it holds leaves it
    /// clean, so it skips the next frame; any other value makes it draw. A stray
    /// capture frame draws too, hence the fresh tries. `prepare` returns whether
    /// its renderer has drawn a first frame; `None`: no capture.
    fn renderer_holds(
        hwnd: Hwnd,
        expected: GlassEffects,
        tries: u32,
        prepare: impl Fn(&mut HashMap<Hwnd, ManagedWindow>) -> bool,
    ) -> Option<bool> {
        for _ in 0..tries {
            let mut windows = HashMap::new();
            if !prepare(&mut windows) {
                return None;
            }
            let renderer = windows.get_mut(&hwnd)?.renderer.as_mut()?;
            if !(0..50).any(|_| matches!(renderer.render_frame(None), Ok(false))) {
                return None;
            }
            renderer.set_effects(expected);
            if matches!(renderer.render_frame(None), Ok(false)) {
                return Some(true);
            }
        }
        Some(false)
    }

    #[test]
    fn set_effects_reaches_live_and_new_renderers() {
        let win = LiquidWindow::new(true);
        let hwnd = win.hwnd();
        let drawn = |w: &mut HashMap<Hwnd, ManagedWindow>| {
            w.get_mut(&hwnd)
                .and_then(|w| w.renderer.as_mut())
                .is_some_and(draw_first_frame)
        };
        // Still effects: moving ones would draw by themselves.
        for effects in [
            GlassEffects::PEARL,
            GlassEffects::SOAP_FILM,
            GlassEffects {
                film: 5.0,
                caustics: f32::NAN,
                ..GlassEffects::OIL_SLICK
            },
        ] {
            let live = |w: &mut HashMap<Hwnd, ManagedWindow>| {
                send(w, attach_cmd(hwnd));
                let ready = drawn(w);
                send(w, set_effects_cmd(hwnd, effects));
                ready
            };
            let rebuilt = |w: &mut HashMap<Hwnd, ManagedWindow>| {
                send(w, attach_cmd(hwnd));
                send(w, set_effects_cmd(hwnd, effects));
                send(w, attach_cmd(hwnd));
                drawn(w)
            };
            let Some(on_live) = renderer_holds(hwnd, effects, 20, live) else {
                eprintln!("SKIP: capture unavailable");
                return;
            };
            assert!(on_live, "live renderer lacks {effects:?}");
            // The live probe ran, so capture works and these may not skip.
            assert_eq!(
                renderer_holds(hwnd, effects, 20, rebuilt),
                Some(true),
                "new renderer lacks {effects:?}"
            );
            assert_eq!(
                renderer_holds(hwnd, GlassEffects::default(), 3, live),
                Some(false),
                "probe cannot see a difference"
            );
        }
    }

    /// Any order of commands against a plain model: the last value set since
    /// the window was attached. Hidden windows, so no renderer is built.
    #[test]
    fn any_command_sequence_keeps_each_windows_effects() {
        let owned = [0; 3].map(|_| LiquidWindow::new(false));
        let ids = owned.each_ref().map(LiquidWindow::hwnd);
        let values = [
            GlassEffects::default(),
            GlassEffects::PEARL,
            GlassEffects::FILM_GRAIN,
            GlassEffects {
                film: f32::NAN,
                speed: f32::INFINITY,
                ..GlassEffects::POOL
            },
        ];
        let mut windows = HashMap::new();
        let mut model = HashMap::new();
        let mut seed: u64 = 1;
        let mut ran = [0; 7];
        for step in 0..4000 {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            let pick = |n: usize| (seed >> 33) as usize % n;
            let hwnd = ids[pick(3)];
            let value = values[(seed >> 17) as usize % values.len()];
            let op = (seed >> 49) as usize % ran.len();
            ran[op] += 1;
            let cmd = match op {
                0 => {
                    model.entry(hwnd).or_insert_with(GlassEffects::default);
                    attach_cmd(hwnd)
                }
                1 => {
                    model.remove(&hwnd);
                    EngineCmd::Detach(hwnd)
                }
                2 => {
                    model.entry(hwnd).and_modify(|e| *e = value);
                    set_effects_cmd(hwnd, value)
                }
                3 => EngineCmd::SetLiquid {
                    hwnd,
                    liquid: liquid_with_presence(0.5),
                },
                4 => EngineCmd::SetWindowOptions {
                    hwnd,
                    options: GlassOptions::default(),
                },
                5 => EngineCmd::SetGlobalLook(LookParams::from_preset(GlassPreset::Liquid)),
                _ => EngineCmd::SetVibrancy(0.5),
            };
            send(&mut windows, cmd);
            assert_eq!(windows.len(), model.len(), "step {step}");
            for (hwnd, want) in &model {
                let got = windows[hwnd].effects;
                assert_eq!(format!("{got:?}"), format!("{want:?}"), "step {step}");
            }
        }
        assert!(ran.iter().all(|&n| n > 400), "{ran:?}");
    }

    #[test]
    fn metrics_retains_capture_mode_when_all_windows_pace_skip() {
        let mut collector = MetricsCollector::default();
        collector.update_state(1, Some(CaptureMode::Session), 30);
        assert_eq!(
            collector.snapshot().capture_mode,
            Some(CaptureMode::Session)
        );
    }
}

#[cfg(test)]
#[path = "tests/selfcheck_first_frame.rs"]
mod selfcheck_first_frame;
