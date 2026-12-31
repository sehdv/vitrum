//! Thread-safe multi-window `GlassEngine` runtime with automatic visibility/occlusion
//! skipping, AC/battery FPS pacing, and smoothed backdrop luminance tracking.

use std::collections::HashMap;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, RwLock};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crate::backdrop::{BackdropArea, BackdropImage};
use crate::dpi::window_scale_factor;
use crate::glass_shader::GlassOutline;
use crate::lens::LensSpec;
use crate::liquid::LiquidParams;
use crate::look::{GlassPreset, LookParams};
use crate::luma::{BackdropReading, BackdropTracker};
use crate::metrics::{GlassMetrics, MetricsCollector, WindowStatus};
use crate::monitor::{MonitorTracker, query_window_monitor};
use crate::power::{PowerPolicy, PowerSource, query_power_source};
use crate::recovery::{RecoveryBackoff, detect_sleep_resume, is_recoverable_error};
use crate::renderer::{GlassOptions, GlassRenderer};
use crate::system_prefs::{
    SystemGlassPrefs, effective_look_for_prefs, query_system_glass_prefs, query_window_rgb,
    query_window_text_rgb, solid_backdrop_for_prefs,
};
use crate::transition::LookTransition;
use crate::types::{CaptureConfig, CaptureError, CaptureMode, Hwnd};
use crate::vibrancy::apply_vibrancy;
use crate::visibility::inspect_window_visibility;

/// A picture and where it lies: what a window shows in place of the screen.
type Picture = (BackdropImage, BackdropArea);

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
    AttachImage {
        hwnd: Hwnd,
        picture: Picture,
        options: GlassOptions,
    },
    SetFallbackImage(Option<BackdropImage>),
    Detach(Hwnd),
    SetGlobalLook(LookParams),
    TransitionGlobalLook(LookParams),
    SetVibrancy(f32),
    SetFollowSystemPrefs(bool),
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
    prefs: SystemGlassPrefs,
    /// Shown on a window that cannot be captured. Set and read by the worker.
    fallback: Option<BackdropImage>,
}

/// What turns a wished look into the look of a renderer.
#[derive(Debug, Clone, Copy)]
struct Looks {
    vibrancy: f32,
    follow: bool,
    prefs: SystemGlassPrefs,
    window_rgb: [f32; 3],
    text_rgb: [f32; 3],
}

impl Looks {
    /// The look for a renderer, and the flat colour it shows in place of the screen.
    fn adapt(
        &self,
        wished: LookParams,
        reading: BackdropReading,
    ) -> (LookParams, Option<[f32; 3]>) {
        let solid = self
            .follow
            .then(|| solid_backdrop_for_prefs(wished, self.prefs, self.window_rgb))
            .flatten();
        let look = if solid.is_some() {
            effective_look_for_prefs(wished, self.prefs)
        } else {
            apply_vibrancy(wished, reading, self.vibrancy)
        };
        (look, solid)
    }

    /// The line along the edge of a pane on a window of this scale: two logical
    /// pixels of the window text colour in high contrast, else none.
    fn outline(&self, scale: f32) -> GlassOutline {
        if self.follow && self.prefs.high_contrast {
            GlassOutline::new(self.text_rgb, 2.0 * scale)
        } else {
            GlassOutline::default()
        }
    }

    /// Following the settings while animations are off: only end states are shown.
    fn still(&self) -> bool {
        self.follow && !self.prefs.animations_enabled
    }

    /// Takes newly read settings and tells whether the looks must be sent again.
    fn refresh(&mut self, prefs: SystemGlassPrefs, window_rgb: [f32; 3]) -> bool {
        let changed = (self.prefs, self.window_rgb) != (prefs, window_rgb);
        (self.prefs, self.window_rgb) = (prefs, window_rgb);
        changed && self.follow
    }
}

fn read_due(since_last_read: Duration, attached: bool) -> bool {
    attached && since_last_read >= Duration::from_secs(1)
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
        // Read before the worker runs, so that the first frame is already right.
        let looks = Looks {
            vibrancy: 0.0,
            follow: true,
            prefs: query_system_glass_prefs(),
            window_rgb: query_window_rgb(),
            text_rgb: query_window_text_rgb(),
        };
        let shared = Arc::new(RwLock::new(SharedSnapshot {
            prefs: looks.prefs,
            ..Default::default()
        }));
        let shared_worker = Arc::clone(&shared);

        let worker = thread::Builder::new()
            .name("vitrum-engine".to_string())
            .spawn(move || run_worker(rx, shared_worker, policy, looks))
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

    /// Attaches glass to `hwnd` over a picture instead of the screen; nothing is
    /// captured. The window keeps the picture until it is attached again or
    /// detached.
    pub fn attach_image(
        &self,
        hwnd: Hwnd,
        image: BackdropImage,
        area: BackdropArea,
        options: GlassOptions,
    ) {
        let _ = self.tx.send(EngineCmd::AttachImage {
            hwnd,
            picture: (image, area),
            options,
        });
    }

    /// Sets the picture shown, covering the window, when a window cannot be
    /// captured for good; `None` removes it. A window already on a picture keeps
    /// it. A window whose status is [`WindowStatus::Fallback`] gets a picture set
    /// later only when attached again; one still being retried (hidden when
    /// attached, or lost later) gets it at its next retry.
    pub fn set_fallback_image(&self, image: Option<BackdropImage>) {
        let _ = self.tx.send(EngineCmd::SetFallbackImage(image));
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

    /// Sets whether the panes follow the Windows high contrast, transparency and
    /// animation settings. On from the start.
    ///
    /// While the panes follow and animations are off, look, lens and liquid
    /// changes show their end state in the next frame. Springs that components of
    /// the app run themselves are the app's own.
    pub fn set_follow_system_prefs(&self, follow: bool) {
        let _ = self.tx.send(EngineCmd::SetFollowSystemPrefs(follow));
    }

    /// Returns the display settings as last read. They are read at start, then
    /// once a second while a window is attached.
    #[must_use]
    pub fn system_prefs(&self) -> SystemGlassPrefs {
        self.shared.read().map(|s| s.prefs).unwrap_or_default()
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
    /// The picture every renderer of this window is built over; `None`: the screen.
    source: Option<Picture>,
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
    /// Every look handed on by `send_look`: the renderer has no getters.
    #[cfg(test)]
    sent: Vec<(LookParams, Option<[f32; 3]>)>,
}

/// Hands the window's wished look, adapted, to its renderer.
fn send_look(win: &mut ManagedWindow, looks: &Looks) {
    let (look, solid) = looks.adapt(win.options.look, win.tracker.reading());
    #[cfg(test)]
    win.sent.push((look, solid));
    if let Some(renderer) = win.renderer.as_mut() {
        renderer.set_look(look);
        renderer.set_solid_backdrop(solid);
    }
}

fn refresh_looks(
    windows: &mut HashMap<Hwnd, ManagedWindow>,
    looks: &mut Looks,
    prefs: SystemGlassPrefs,
    window_rgb: [f32; 3],
) {
    if looks.refresh(prefs, window_rgb) {
        windows.values_mut().for_each(|win| send_look(win, looks));
    }
}

/// Moves the look transition on by `dt` seconds. While still, it and the lens and
/// presence movements jump to their end. Runs after the commands, before the frames.
fn step_motion(
    windows: &mut HashMap<Hwnd, ManagedWindow>,
    global_look: &mut Option<LookParams>,
    look_transition: &mut LookTransition,
    looks: &Looks,
    dt: f32,
) {
    let still = looks.still();
    if look_transition.is_active() {
        if still {
            while look_transition.step(1.0) {}
        } else {
            look_transition.step(dt);
        }
        let cur_look = look_transition.current();
        *global_look = Some(cur_look);
        for win in windows.values_mut() {
            win.options.look = cur_look;
            send_look(win, looks);
        }
    }
    if still {
        for renderer in windows.values_mut().filter_map(|w| w.renderer.as_mut()) {
            renderer.finish_motion();
        }
    }
}

fn run_worker(
    rx: Receiver<EngineCmd>,
    shared: Arc<RwLock<SharedSnapshot>>,
    policy: PowerPolicy,
    mut looks: Looks,
) {
    let mut windows: HashMap<Hwnd, ManagedWindow> = HashMap::new();
    let mut global_look: Option<LookParams> = None;
    let mut look_transition = LookTransition::new(LookParams::default());
    let mut metrics = MetricsCollector::default();
    let mut power = query_power_source();
    let mut last_power_check = Instant::now();
    let mut last_step = Instant::now();
    let mut last_prefs_read = Instant::now();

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
                    &mut looks,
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
                        &mut looks,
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

        // After the commands and before the frames: a window attached after a
        // long idle gets fresh settings before its first frame.
        if read_due(last_prefs_read.elapsed(), !windows.is_empty()) {
            last_prefs_read = Instant::now();
            let prefs = query_system_glass_prefs();
            if let Ok(mut snap) = shared.write() {
                snap.prefs = prefs;
            }
            refresh_looks(&mut windows, &mut looks, prefs, query_window_rgb());
            // No look to send again: the outline is handed on before every frame.
            looks.text_rgb = query_window_text_rgb();
        }

        let dt = last_step.elapsed().as_secs_f32();
        last_step = Instant::now();
        step_motion(
            &mut windows,
            &mut global_look,
            &mut look_transition,
            &looks,
            dt,
        );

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
                match attach_renderer(
                    hwnd,
                    win.options,
                    win.liquid,
                    &looks,
                    &mut win.source,
                    fallback_image(&shared),
                ) {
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
                match attach_renderer(
                    hwnd,
                    win.options,
                    win.liquid,
                    &looks,
                    &mut win.source,
                    fallback_image(&shared),
                ) {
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
            // Every time, so that a new renderer and a new scale, colour or setting
            // all get it; an unchanged outline does nothing.
            if let Some(renderer) = win.renderer.as_mut() {
                renderer.set_outline(looks.outline(window_scale_factor(hwnd)));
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

                    // Sample backdrop luma on first frame and every 8th frame thereafter.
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
                        if looks.vibrancy > 0.001 {
                            send_look(win, &looks);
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

/// The options and solid colour a new renderer starts with. No frame has been
/// sampled for it yet, so vibrancy waits for the first sample.
fn creation_look(options: GlassOptions, looks: &Looks) -> (GlassOptions, Option<[f32; 3]>) {
    let looks = Looks {
        vibrancy: 0.0,
        ..*looks
    };
    let (look, solid) = looks.adapt(options.look, BackdropReading::default());
    (GlassOptions { look, ..options }, solid)
}

fn fallback_image(shared: &RwLock<SharedSnapshot>) -> Option<BackdropImage> {
    shared.read().ok().and_then(|s| s.fallback.clone())
}

#[cfg(test)]
thread_local! {
    /// Set by a test to make every capture on its thread fail.
    static CAPTURE_FAILS: std::cell::Cell<Option<fn() -> CaptureError>> =
        const { std::cell::Cell::new(None) };
}

fn attach_capture(hwnd: Hwnd, options: GlassOptions) -> Result<GlassRenderer, CaptureError> {
    #[cfg(test)]
    if let Some(failure) = CAPTURE_FAILS.get() {
        return Err(failure());
    }
    GlassRenderer::attach(hwnd, CaptureConfig::default(), options)
}

/// The one way to build a window's renderer, so that none starts without its liquid values
/// or its adapted look. Over `source` if the window has one, else over the screen.
/// When that fails for good, `fallback` becomes the window's source.
fn attach_renderer(
    hwnd: Hwnd,
    options: GlassOptions,
    liquid: LiquidParams,
    looks: &Looks,
    source: &mut Option<Picture>,
    fallback: Option<BackdropImage>,
) -> Result<GlassRenderer, CaptureError> {
    let (options, solid) = creation_look(options, looks);
    let over = |(image, area): &Picture| GlassRenderer::attach_image(hwnd, image, *area, options);
    let mut renderer = match source {
        Some(picture) => over(picture)?,
        None => match attach_capture(hwnd, options) {
            Ok(renderer) => renderer,
            Err(err) => {
                let Some(image) = fallback.filter(|_| {
                    !is_recoverable_error(&err)
                        && inspect_window_visibility(hwnd)
                            != crate::visibility::WindowVisibility::Destroyed
                }) else {
                    return Err(err);
                };
                log::warn!("vitrum cannot capture {hwnd:?}, showing the fallback: {err}");
                let picture = (image, BackdropArea::Window);
                let renderer = over(&picture)?;
                *source = Some(picture);
                renderer
            }
        },
    };
    renderer.set_solid_backdrop(solid);
    renderer.set_liquid(liquid);
    Ok(renderer)
}

fn handle_cmd(
    cmd: EngineCmd,
    windows: &mut HashMap<Hwnd, ManagedWindow>,
    global_look: &mut Option<LookParams>,
    look_transition: &mut LookTransition,
    looks: &mut Looks,
    shared: &Arc<RwLock<SharedSnapshot>>,
) -> bool {
    // An attach over a picture differs only in the source the window starts with.
    let (cmd, mut source) = match cmd {
        EngineCmd::AttachImage {
            hwnd,
            picture,
            options,
        } => (EngineCmd::Attach { hwnd, options }, Some(picture)),
        cmd => (cmd, None),
    };
    match cmd {
        // Turned into `Attach` above.
        EngineCmd::AttachImage { .. } => true,
        EngineCmd::SetFallbackImage(image) => {
            if let Ok(mut snap) = shared.write() {
                snap.fallback = image;
            }
            true
        }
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
                        source,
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
                        #[cfg(test)]
                        sent: Vec::new(),
                    },
                );
                return true;
            }
            let fallback = fallback_image(shared);
            match attach_renderer(hwnd, options, liquid, looks, &mut source, fallback) {
                Ok(renderer) => {
                    windows.insert(
                        hwnd,
                        ManagedWindow {
                            renderer: Some(renderer),
                            options,
                            liquid,
                            source,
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
                            #[cfg(test)]
                            sent: Vec::new(),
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
                                source,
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
                                #[cfg(test)]
                                sent: Vec::new(),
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
                send_look(win, looks);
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
            looks.vibrancy = if strength.is_finite() {
                strength.clamp(0.0, 1.0)
            } else {
                0.0
            };
            windows.values_mut().for_each(|win| send_look(win, looks));
            true
        }
        EngineCmd::SetFollowSystemPrefs(follow) => {
            if looks.follow != follow {
                looks.follow = follow;
                windows.values_mut().for_each(|win| send_look(win, looks));
            }
            true
        }
        EngineCmd::SetWindowOptions { hwnd, options } => {
            if let Some(win) = windows.get_mut(&hwnd) {
                win.options = options;
                let (look, _) = looks.adapt(options.look, win.tracker.reading());
                if let Some(renderer) = win.renderer.as_mut() {
                    renderer.set_options(GlassOptions { look, ..options });
                }
                send_look(win, looks);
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
#[path = "tests/selfcheck_follow_prefs.rs"]
mod selfcheck_follow_prefs;

#[cfg(test)]
#[path = "tests/selfcheck_high_contrast.rs"]
mod selfcheck_high_contrast;

#[cfg(test)]
#[path = "tests/engine_still.rs"]
mod still;

#[cfg(test)]
#[path = "tests/selfcheck_still.rs"]
mod selfcheck_still;

#[cfg(test)]
#[path = "tests/fallback_image.rs"]
mod fallback_image_tests;

#[cfg(test)]
#[path = "tests/selfcheck_fallback_image.rs"]
mod selfcheck_fallback_image;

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
        let mut looks = settings();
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
            &mut looks,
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
            &mut looks,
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
        let mut looks = settings();
        let shared = Arc::new(RwLock::new(SharedSnapshot::default()));

        handle_cmd(
            EngineCmd::Attach {
                hwnd,
                options: GlassOptions::default(),
            },
            &mut windows,
            &mut global_look,
            &mut look_transition,
            &mut looks,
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
    pub(super) struct LiquidWindow(pub(super) windows::Win32::Foundation::HWND);

    impl LiquidWindow {
        pub(super) fn new(visible: bool) -> Self {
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

        pub(super) fn hwnd(&self) -> Hwnd {
            Hwnd::new(self.0.0 as isize).expect("non-null HWND")
        }
    }

    impl Drop for LiquidWindow {
        fn drop(&mut self) {
            // SAFETY: Owned test window handle.
            let _ = unsafe { windows::Win32::UI::WindowsAndMessaging::DestroyWindow(self.0) };
        }
    }

    pub(super) fn liquid_with_presence(presence: f32) -> LiquidParams {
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
            let mut looks = settings();
            let shared = Arc::new(RwLock::new(SharedSnapshot::default()));
            let mut send = |windows: &mut HashMap<Hwnd, ManagedWindow>, cmd| {
                assert!(handle_cmd(
                    cmd,
                    windows,
                    &mut global_look,
                    &mut look_transition,
                    &mut looks,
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
                &settings(),
                &mut None,
                None,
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
    pub(super) fn draw_first_frame(renderer: &mut GlassRenderer) -> bool {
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
        let mut looks = settings();
        let shared = Arc::new(RwLock::new(SharedSnapshot::default()));
        let mut send = |windows: &mut HashMap<Hwnd, ManagedWindow>, cmd| {
            handle_cmd(
                cmd,
                windows,
                &mut global_look,
                &mut look_transition,
                &mut looks,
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

    /// Following on, with settings that leave every pane glass.
    pub(super) fn settings() -> Looks {
        Looks {
            vibrancy: 0.0,
            follow: true,
            prefs: SystemGlassPrefs::default(),
            window_rgb: WINDOW_RGB,
            text_rgb: [1.0; 3],
        }
    }

    pub(super) const WINDOW_RGB: [f32; 3] = [0.1, 0.2, 0.3];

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
