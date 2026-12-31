//! Thread-safe multi-window `GlassEngine` runtime with automatic visibility/occlusion
//! skipping, AC/battery FPS pacing, and smoothed backdrop luminance tracking.

use std::collections::HashMap;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, RwLock};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crate::lens::{LensSpec, MAX_LENSES};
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
    /// The wanted lens of every slot, kept for the renderers still to come.
    lenses: [Option<LensSpec>; MAX_LENSES],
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
                match attach_renderer(hwnd, win.options, win.liquid, &win.lenses) {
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
                match attach_renderer(hwnd, win.options, win.liquid, &win.lenses) {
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
                    #[cfg(test)]
                    tests::drew(hwnd, win.renderer.as_mut());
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

/// The one way to build a window's renderer, so that none starts without its liquid values and lenses.
fn attach_renderer(
    hwnd: Hwnd,
    options: GlassOptions,
    liquid: LiquidParams,
    lenses: &[Option<LensSpec>; MAX_LENSES],
) -> Result<GlassRenderer, CaptureError> {
    let mut renderer = GlassRenderer::attach(hwnd, CaptureConfig::default(), options)?;
    renderer.set_liquid(liquid);
    for (slot, spec) in lenses.iter().enumerate() {
        renderer.set_lens_snapped(slot, *spec);
    }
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
            let liquid = windows
                .remove(&hwnd)
                .map_or_else(Default::default, |w| w.liquid);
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
                        lenses: [None; MAX_LENSES],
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
            match attach_renderer(hwnd, options, liquid, &[None; MAX_LENSES]) {
                Ok(renderer) => {
                    windows.insert(
                        hwnd,
                        ManagedWindow {
                            renderer: Some(renderer),
                            options,
                            liquid,
                            lenses: [None; MAX_LENSES],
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
                                lenses: [None; MAX_LENSES],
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
                && let Some(kept) = win.lenses.get_mut(slot)
            {
                *kept = spec;
                if let Some(renderer) = win.renderer.as_mut() {
                    renderer.set_lens(slot, spec);
                }
            }
            true
        }
        EngineCmd::SetLensSnapped { hwnd, slot, spec } => {
            if let Some(win) = windows.get_mut(&hwnd)
                && let Some(kept) = win.lenses.get_mut(slot)
            {
                *kept = spec;
                if let Some(renderer) = win.renderer.as_mut() {
                    renderer.set_lens_snapped(slot, spec);
                }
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

    pub(super) type Lenses = [Option<LensSpec>; MAX_LENSES];

    /// One command to the worker, from tests that hold its state themselves.
    pub(super) fn handle(
        cmd: EngineCmd,
        windows: &mut HashMap<Hwnd, ManagedWindow>,
        global_look: &mut Option<LookParams>,
        transition: &mut LookTransition,
        vibrancy: &mut f32,
        shared: &Arc<RwLock<SharedSnapshot>>,
    ) -> bool {
        handle_cmd(cmd, windows, global_look, transition, vibrancy, shared)
    }

    /// The renderer the worker makes for a window that keeps `lenses`.
    pub(super) fn renderer_with(
        hwnd: Hwnd,
        options: GlassOptions,
        lenses: &Lenses,
    ) -> Result<GlassRenderer, CaptureError> {
        attach_renderer(hwnd, options, LiquidParams::default(), lenses)
    }

    /// The window whose next drawn frame is probed, and the lenses it must hold.
    pub(super) static PROBE: std::sync::Mutex<Option<(isize, Lenses)>> =
        std::sync::Mutex::new(None);
    pub(super) static PROBED: std::sync::Mutex<Option<bool>> = std::sync::Mutex::new(None);

    pub(super) fn lock<T>(mutex: &std::sync::Mutex<T>) -> std::sync::MutexGuard<'_, T> {
        mutex
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Sets every slot to what it should already be: only a renderer that had exactly
    /// these lenses, in place and fully visible, has nothing to animate afterwards.
    pub(super) fn drew(hwnd: Hwnd, renderer: Option<&mut GlassRenderer>) {
        let mut probe = lock(&PROBE);
        if probe.is_some_and(|(asked, _)| asked == hwnd.0)
            && let Some(renderer) = renderer
            && let Some((_, want)) = probe.take()
        {
            for (slot, spec) in want.into_iter().enumerate() {
                renderer.set_lens(slot, spec);
            }
            *lock(&PROBED) = Some(!renderer.is_animating());
        }
    }

    /// A small window of our own, inside a 1024 x 768 screen.
    pub(super) struct TestWindow(windows::Win32::Foundation::HWND);

    impl TestWindow {
        pub(super) fn hidden() -> Self {
            use windows::Win32::UI::WindowsAndMessaging::{
                CreateWindowExW, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW,
                WS_EX_TOPMOST, WS_POPUP,
            };
            use windows_core::w;
            // SAFETY: A system window class needs no registration; valid parameters.
            let win = unsafe {
                CreateWindowExW(
                    WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST,
                    w!("STATIC"),
                    w!("vitrum-keep-lenses"),
                    WS_POPUP,
                    600,
                    400,
                    120,
                    80,
                    None,
                    None,
                    None,
                    None,
                )
            };
            Self(win.expect("create test HWND"))
        }

        pub(super) fn show(&self) {
            use windows::Win32::UI::WindowsAndMessaging::{SW_SHOWNOACTIVATE, ShowWindow};
            // SAFETY: Our own live window, on its own thread.
            let _ = unsafe { ShowWindow(self.0, SW_SHOWNOACTIVATE) };
        }

        pub(super) fn hwnd(&self) -> Hwnd {
            Hwnd::new(self.0.0 as isize).expect("non-null HWND")
        }
    }

    impl Drop for TestWindow {
        fn drop(&mut self) {
            // SAFETY: Owned test window.
            let _ = unsafe { windows::Win32::UI::WindowsAndMessaging::DestroyWindow(self.0) };
        }
    }

    /// Returns once the engine has handled every command sent before: it answers for a
    /// window attached after them.
    pub(super) fn settle(engine: &GlassEngine) {
        let marker = TestWindow::hidden();
        let hwnd = marker.hwnd();
        let patient = Duration::from_secs(60);
        engine.attach(hwnd, GlassOptions::default());
        assert!(wait_until(patient, || engine.status(hwnd).is_some()));
        engine.detach(hwnd);
        assert!(wait_until(patient, || engine.status(hwnd).is_none()));
    }

    // Every order of four commands, against a model that is one optional array.
    #[test]
    fn lenses_are_recorded_for_the_attached_window_only() {
        #[derive(Debug, Clone, Copy)]
        enum Op {
            Set(usize, Option<f32>),
            Snap(usize, Option<f32>),
            Attach,
            Detach,
        }
        const OPS: [Op; 10] = [
            Op::Set(0, Some(1.0)),
            Op::Set(0, None),
            Op::Snap(0, Some(2.0)),
            Op::Snap(0, None),
            Op::Set(MAX_LENSES - 1, Some(3.0)),
            Op::Set(MAX_LENSES, Some(4.0)),
            Op::Snap(usize::MAX, Some(5.0)),
            Op::Set(1, Some(6.0)),
            Op::Attach,
            Op::Detach,
        ];
        let lens = |x: f32| LensSpec::capsule(x, 2.0, 30.0, 20.0);

        let (window, other) = (TestWindow::hidden(), TestWindow::hidden());
        let (hwnd, other) = (window.hwnd(), other.hwnd());
        let mut windows = HashMap::new();
        let mut global_look = None;
        let mut transition = LookTransition::new(LookParams::default());
        let mut vibrancy = 0.0;
        let shared = Arc::new(RwLock::new(SharedSnapshot::default()));
        let mut send = |windows: &mut HashMap<Hwnd, ManagedWindow>, cmd| {
            handle_cmd(
                cmd,
                windows,
                &mut global_look,
                &mut transition,
                &mut vibrancy,
                &shared,
            )
        };
        let attach = |hwnd| EngineCmd::Attach {
            hwnd,
            options: GlassOptions::default(),
        };
        send(&mut windows, attach(other));
        let spec = Some(lens(9.0));
        send(
            &mut windows,
            EngineCmd::SetLens {
                hwnd: other,
                slot: 0,
                spec,
            },
        );
        let mut others: Lenses = [None; MAX_LENSES];
        others[0] = spec;

        for case in 0..OPS.len().pow(4) {
            send(&mut windows, EngineCmd::Detach(hwnd));
            let mut model: Option<Lenses> = None;
            let ops = [0, 1, 2, 3].map(|i| OPS[case / OPS.len().pow(i) % OPS.len()]);
            for op in ops {
                let cmd = match op {
                    Op::Set(slot, x) => EngineCmd::SetLens {
                        hwnd,
                        slot,
                        spec: x.map(lens),
                    },
                    Op::Snap(slot, x) => EngineCmd::SetLensSnapped {
                        hwnd,
                        slot,
                        spec: x.map(lens),
                    },
                    Op::Attach => attach(hwnd),
                    Op::Detach => EngineCmd::Detach(hwnd),
                };
                send(&mut windows, cmd);
                match op {
                    Op::Set(slot, x) | Op::Snap(slot, x) => {
                        if let Some(kept) = model.as_mut().and_then(|m| m.get_mut(slot)) {
                            *kept = x.map(lens);
                        }
                    }
                    Op::Attach => model = Some([None; MAX_LENSES]),
                    Op::Detach => model = None,
                }
                assert_eq!(windows.get(&hwnd).map(|w| w.lenses), model, "{ops:?}");
                assert_eq!(windows[&other].lenses, others, "{ops:?}");
            }
        }
    }

    // One test for all scenes: they share the switches above. Waits are generous because
    // Windows can hold up a capture.
    #[test]
    fn every_renderer_draws_with_the_recorded_lenses() {
        let _switch = lock(&SWITCH);
        let patient = Duration::from_secs(60);
        let lens = |x: f32| LensSpec::capsule(x, 10.0, 30.0, 20.0);
        let probe = |hwnd: Hwnd, want: Lenses| {
            *lock(&PROBED) = None;
            *lock(&PROBE) = Some((hwnd.0, want));
        };
        let probed = || {
            assert!(wait_until(patient, || lock(&PROBED).is_some()), "no frame");
            *lock(&PROBED)
        };
        let mut want: Lenses = [None; MAX_LENSES];
        want[0] = Some(lens(5.0));
        want[2] = Some(lens(40.0));
        want[MAX_LENSES - 1] = Some(lens(80.0));

        // Set while there is no renderer: the first frame has them, snapped.
        let window = TestWindow::hidden();
        let hwnd = window.hwnd();
        let engine = GlassEngine::default();
        engine.attach(hwnd, GlassOptions::default());
        assert!(wait_until(patient, || engine.status(hwnd).is_some()));
        engine.set_lens(hwnd, 0, Some(lens(60.0)));
        engine.set_lens(hwnd, 0, want[0]);
        engine.set_lens(hwnd, 1, Some(lens(20.0)));
        engine.set_lens(hwnd, 1, None);
        engine.set_lens_snapped(hwnd, 2, want[2]);
        engine.set_lens(hwnd, 3, Some(lens(20.0)));
        engine.set_lens_snapped(hwnd, 3, None);
        engine.set_lens(hwnd, MAX_LENSES - 1, want[MAX_LENSES - 1]);
        engine.set_lens(hwnd, MAX_LENSES, Some(lens(20.0)));
        settle(&engine);
        probe(hwnd, want);
        window.show();
        // Without WGC (headless runner) nothing is ever drawn: skip.
        if !wait_until(patient, || lock(&PROBED).is_some()) {
            assert_eq!(engine.metrics().frames_rendered, 0);
            return;
        }
        assert_eq!(probed(), Some(true), "first frame");

        // A renderer the loop makes anew, after a change and a removal.
        STARVED.store(hwnd.0, SeqCst);
        REBUILDS.store(0, SeqCst);
        want[0] = Some(lens(50.0));
        want[2] = None;
        engine.set_lens(hwnd, 0, want[0]);
        engine.set_lens(hwnd, 2, None);
        assert!(wait_until(patient, || REBUILDS.load(SeqCst) > 0));
        probe(hwnd, want);
        STARVED.store(0, SeqCst);
        assert_eq!(probed(), Some(true), "rebuilt renderer");
        drop(engine);

        // Set right after the attach of a shown window.
        let engine = GlassEngine::default();
        engine.attach(hwnd, GlassOptions::default());
        for (slot, spec) in want.into_iter().enumerate() {
            engine.set_lens_snapped(hwnd, slot, spec);
        }
        assert!(wait_until(patient, || engine.metrics().frames_rendered > 0));
        settle(&engine);
        probe(hwnd, want);
        engine.set_cursor(hwnd, Some([10.0, 10.0]));
        assert_eq!(probed(), Some(true), "attached renderer");

        // A new attach is a new start.
        engine.attach(hwnd, GlassOptions::default());
        settle(&engine);
        probe(hwnd, [None; MAX_LENSES]);
        engine.set_cursor(hwnd, Some([20.0, 10.0]));
        assert_eq!(probed(), Some(true), "attached again");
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

    pub(super) fn wait_until(limit: Duration, mut done: impl FnMut() -> bool) -> bool {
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
                &[None; MAX_LENSES],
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

#[cfg(test)]
#[path = "tests/selfcheck_keep_lenses.rs"]
mod selfcheck_keep_lenses;
