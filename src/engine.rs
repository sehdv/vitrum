//! Thread-safe multi-window `GlassEngine` runtime with automatic visibility/occlusion
//! skipping, AC/battery FPS pacing, and smoothed backdrop luminance tracking.

use std::collections::{HashMap, VecDeque};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, RwLock};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crate::backdrop::{BackdropArea, BackdropImage};
use crate::backdrop_grid::BackdropGrid;
use crate::calm::CalmParams;
use crate::dpi::window_scale_factor;
use crate::effects::{EffectClock, GlassEffects};
use crate::glass_shader::GlassOutline;
use crate::lens::{LensSpec, MAX_LENSES};
use crate::liquid::LiquidParams;
use crate::look::{GlassPreset, LookParams};
use crate::luma::{BackdropReading, BackdropTracker};
use crate::metrics::{GlassMetrics, MetricsCollector, WindowStatus};
use crate::monitor::{MonitorTracker, query_window_monitor};
use crate::power::{PowerPolicy, PowerSource, query_power_source};
use crate::recovery::{RecoveryBackoff, detect_sleep_resume, is_recoverable_error};
use crate::renderer::{GlassOptions, GlassRenderer};
use crate::sensor::{BackdropEvent, Watch, WatchId};
use crate::system_prefs::{
    SystemGlassPrefs, effective_look_for_prefs, query_system_glass_prefs, query_window_rgb,
    query_window_text_rgb, solid_backdrop_for_prefs,
};
use crate::transition::LookTransition;
use crate::types::{CaptureConfig, CaptureError, CaptureMode, Hwnd};
use crate::vibrancy::apply_vibrancy;
use crate::visibility::inspect_window_visibility;

#[path = "engine_sense.rs"]
mod engine_sense;
use engine_sense::Sense;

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
    SetEffects {
        hwnd: Hwnd,
        effects: GlassEffects,
    },
    SetWatch {
        hwnd: Hwnd,
        id: WatchId,
        watch: Option<Watch>,
    },
    SetCalm {
        hwnd: Hwnd,
        calm: CalmParams,
    },
    SetGrid {
        hwnd: Hwnd,
        on: bool,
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
    /// The backdrop events the app has not taken yet, oldest first.
    events: HashMap<Hwnd, VecDeque<BackdropEvent>>,
    grids: HashMap<Hwnd, BackdropGrid>,
}

impl SharedSnapshot {
    /// Adds what was just found behind `hwnd`.
    fn keep_backdrop(
        &mut self,
        hwnd: Hwnd,
        events: Vec<BackdropEvent>,
        grid: Option<BackdropGrid>,
    ) {
        if !events.is_empty() {
            let queue = self.events.entry(hwnd).or_default();
            queue.extend(events);
            queue.drain(..queue.len().saturating_sub(MAX_EVENTS));
        }
        if let Some(grid) = grid {
            self.grids.insert(hwnd, grid);
        }
    }
}

/// How many backdrop events of a window wait for the app.
const MAX_EVENTS: usize = 256;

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

    /// The effects a renderer gets for the wished ones: while still, film, water
    /// light and grain do not move.
    fn effects(&self, wished: GlassEffects) -> GlassEffects {
        if self.still() {
            GlassEffects {
                speed: 0.0,
                grain_motion: false,
                ..wished
            }
        } else {
            wished
        }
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
    /// it. A live window still without glass, also one whose attach failed, gets a
    /// picture set later at its next retry (once shown), if its error is for good.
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
    /// changes show their end state in the next frame, and the window's effects,
    /// moving grain included, stand still. Springs that components of the app run
    /// themselves are the app's own.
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

    /// Sets the effects of `hwnd`, kept until it is detached.
    pub fn set_effects(&self, hwnd: Hwnd, effects: GlassEffects) {
        let _ = self.tx.send(EngineCmd::SetEffects { hwnd, effects });
    }

    /// Adds, replaces or (with `None`) removes a watch on what lies behind `hwnd`, kept
    /// until it is detached. A window holds at most 64; one more is ignored.
    pub fn set_watch(&self, hwnd: Hwnd, id: WatchId, watch: Option<Watch>) {
        let _ = self.tx.send(EngineCmd::SetWatch { hwnd, id, watch });
    }

    /// Sets how slowly the glass of `hwnd` follows its backdrop, kept until it is detached.
    pub fn set_calm(&self, hwnd: Hwnd, calm: CalmParams) {
        let _ = self.tx.send(EngineCmd::SetCalm { hwnd, calm });
    }

    /// Turns the brightness grid of what lies behind `hwnd` on or off; off by default,
    /// kept until it is detached.
    pub fn set_grid(&self, hwnd: Hwnd, on: bool) {
        let _ = self.tx.send(EngineCmd::SetGrid { hwnd, on });
    }

    /// Takes the watch events of `hwnd` since the last call, oldest first; at most the
    /// newest 256 are kept. No event is handed out twice. A new renderer, as after a new
    /// attach or a lost device, starts every watch anew: `Still` can then follow `Still`
    /// without a `Changed` between.
    #[must_use]
    pub fn take_backdrop_events(&self, hwnd: Hwnd) -> Vec<BackdropEvent> {
        self.shared
            .write()
            .ok()
            .and_then(|mut s| s.events.remove(&hwnd))
            .map(Vec::from)
            .unwrap_or_default()
    }

    /// Returns the newest brightness grid of `hwnd` while its grid is on.
    #[must_use]
    pub fn backdrop_grid(&self, hwnd: Hwnd) -> Option<BackdropGrid> {
        self.shared
            .read()
            .ok()
            .and_then(|s| s.grids.get(&hwnd).cloned())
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
    sense: Sense,
    /// The time the effects have reached, kept for the renderers still to come.
    effect_clock: EffectClock,
    /// The picture every renderer of this window is built over; `None`: the screen.
    source: Option<Picture>,
    /// The wanted lens of every slot, kept for the renderers still to come.
    lenses: [Option<LensSpec>; MAX_LENSES],
    tracker: BackdropTracker,
    monitor: MonitorTracker,
    recovery: RecoveryBackoff,
    next_recovery_at: Option<Instant>,
    /// Since when the renderer has been asked without giving a result.
    waiting_since: Option<Instant>,
    status: WindowStatus,
    /// What the last failed attempt makes a window without glass read as.
    failed_as: WindowStatus,
    /// Whether a renderer was made since the attach.
    had_glass: bool,
    last_render: Instant,
    frame_counter: u64,
    /// Clear from a drawn frame until the reading has arrived at what is behind.
    settled: bool,
    last_pacing: Option<Duration>,
    was_rendered: bool,
    /// Every look handed on by `send_look`: the renderer has no getters.
    #[cfg(test)]
    sent: Vec<(LookParams, Option<[f32; 3]>)>,
    /// Every effects value handed on by `send_effects`.
    #[cfg(test)]
    sent_effects: Vec<GlassEffects>,
}

/// How long a window over the screen draws nothing before it is sampled for that
/// reason, so that a moving backdrop gets no samples beside those of its frames.
const QUIET: Duration = Duration::from_millis(100);

impl ManagedWindow {
    /// Whether the worker still has to come back to this window for its reading.
    fn awaits_sample(&self, looks: &Looks) -> bool {
        !self.settled
            && self.renderer.is_some()
            && self.status == WindowStatus::Running
            // A solid pane shows nothing of what is behind it.
            && looks.adapt(self.options.look, self.tracker.reading()).1.is_none()
    }

    /// Whether to sample now, in a turn with nothing to draw.
    fn idle_sample_due(&self, looks: &Looks) -> bool {
        self.awaits_sample(looks) && (self.source.is_some() || self.last_render.elapsed() >= QUIET)
    }
}

/// Samples what is behind the window.
fn sample_backdrop(win: &mut ManagedWindow, looks: &Looks) {
    let sample = win
        .renderer
        .as_ref()
        .and_then(GlassRenderer::sample_tiny_backdrop_bgra);
    ingest_sample(win, looks, sample.as_deref());
}

/// Takes a sample into the reading and hands on what changed. The reading has
/// settled when a sample changes nothing to speak of, or when there is none.
fn ingest_sample(win: &mut ManagedWindow, looks: &Looks, sample: Option<&[u8]>) {
    let before = win.tracker.reading();
    // The first frame's value is taken whole, not smoothed.
    if sample.is_some() && win.frame_counter == 1 {
        win.tracker = BackdropTracker::default();
    }
    let reading = sample.map_or(before, |bgra| win.tracker.ingest_bgra(bgra));
    let close = |a: f32, b: f32| (a - b).abs() < 0.001;
    win.settled = close(before.luma, reading.luma)
        && (0..3).all(|i| close(before.dominant_rgb[i], reading.dominant_rgb[i]));
    if !win.settled {
        hand_on_reading(win, looks);
    }
}

/// Gives the renderer the window's reading, if it has one yet. A new renderer
/// would else start without it.
fn hand_on_reading(win: &mut ManagedWindow, looks: &Looks) {
    let reading = win.tracker.reading();
    if reading == BackdropReading::default() {
        return;
    }
    if let Some(renderer) = win.renderer.as_mut() {
        renderer.set_backdrop_luma(reading.luma);
    }
    // Only vibrancy puts the reading into the look.
    if looks.vibrancy > 0.001 {
        send_look(win, looks);
    }
}

/// Hands the window's wished effects, adapted, to its renderer.
fn send_effects(win: &mut ManagedWindow, looks: &Looks) {
    let effects = looks.effects(win.effects);
    #[cfg(test)]
    win.sent_effects.push(effects);
    if let Some(renderer) = win.renderer.as_mut() {
        renderer.set_effects(effects);
    }
}

/// Hands the window's wished look and effects, adapted, to its renderer.
fn send_look(win: &mut ManagedWindow, looks: &Looks) {
    let (look, solid) = looks.adapt(win.options.look, win.tracker.reading());
    #[cfg(test)]
    win.sent.push((look, solid));
    if let Some(renderer) = win.renderer.as_mut() {
        renderer.set_look(look);
        renderer.set_solid_backdrop(solid);
    }
    send_effects(win, looks);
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

/// What a window without glass reads as after a failed attempt.
fn failed_status(err: &CaptureError) -> WindowStatus {
    if is_recoverable_error(err) {
        WindowStatus::Recovering
    } else {
        WindowStatus::Fallback
    }
}

/// Plans the next attempt. A window that had glass reads as recovering, whatever the error.
fn rebuild_failed(win: &mut ManagedWindow, err: &CaptureError) {
    let delay = win.recovery.next_delay_capped(Duration::from_secs(3));
    win.next_recovery_at = Some(Instant::now() + delay);
    win.failed_as = failed_status(err);
    win.status = waiting_status(win);
}

/// What a window reads as while it waits for its next attempt.
fn waiting_status(win: &ManagedWindow) -> WindowStatus {
    if win.had_glass {
        WindowStatus::Recovering
    } else {
        win.failed_as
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
                    win.sense.pause(win.renderer.as_mut());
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
                    (win.liquid, win.effects),
                    &looks,
                    &mut win.source,
                    fallback_image(&shared),
                    &win.lenses,
                ) {
                    Ok(reattached) => {
                        win.renderer = Some(reattached);
                        win.had_glass = true;
                        hand_on_reading(win, &looks);
                        win.waiting_since = None;
                        win.recovery.reset();
                        win.next_recovery_at = None;
                        win.last_pacing = None;
                        win.status = WindowStatus::Running;
                    }
                    Err(err) => {
                        rebuild_failed(win, &err);
                        continue;
                    }
                }
            }

            if let Some(retry_at) = win.next_recovery_at {
                if Instant::now() < retry_at {
                    // Back in sight, it no longer reads as paused until the attempt.
                    if matches!(win.status, WindowStatus::Paused(_)) {
                        win.status = waiting_status(win);
                    }
                    metrics.record_skipped();
                    continue;
                }
                // Drop any previous renderer so its DirectComposition target is freed first.
                win.renderer = None;
                match attach_renderer(
                    hwnd,
                    win.options,
                    (win.liquid, win.effects),
                    &looks,
                    &mut win.source,
                    fallback_image(&shared),
                    &win.lenses,
                ) {
                    Ok(reattached) => {
                        #[cfg(test)]
                        tests::count_rebuild(hwnd);
                        win.renderer = Some(reattached);
                        win.had_glass = true;
                        hand_on_reading(win, &looks);
                        win.waiting_since = None;
                        win.recovery.reset();
                        win.next_recovery_at = None;
                        win.last_pacing = None;
                        win.status = WindowStatus::Running;
                    }
                    Err(err) => {
                        rebuild_failed(win, &err);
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
                win.sense.pause(win.renderer.as_mut());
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
            win.sense.give(renderer);
            let render_res = starved.map_or_else(|| draw(renderer, &mut win.effect_clock), Err);
            if render_res.is_ok() {
                win.waiting_since = None;
            }
            // Also when nothing was drawn: `Still` needs no new frame.
            win.sense.collect(hwnd, renderer, &shared);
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

                    win.settled = false;
                    // A solid pane has no blur to sample, so its next glass frame counts as the
                    // first one again.
                    let (_, solid) = looks.adapt(win.options.look, win.tracker.reading());
                    if solid.is_some() {
                        win.frame_counter = 0;
                    }
                    // Sample backdrop luma on first frame and every 8th frame thereafter.
                    // shortcut: a readback that fails on a first frame after solid is retried on
                    // the 8th and smoothed into the old value; retry sooner if that is ever seen.
                    else if win.frame_counter == 1 || win.frame_counter.is_multiple_of(8) {
                        sample_backdrop(win, &looks);
                    }
                }
                Ok(false) => {
                    win.status = WindowStatus::Running;
                    active_mode = win.renderer.as_ref().map(GlassRenderer::mode);
                    metrics.record_skipped();
                    // A window at rest draws no frame that would take the samples.
                    if win.idle_sample_due(&looks) {
                        sample_backdrop(win, &looks);
                    }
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

/// Renders a frame at the window's effect time, which the renderer moves on. No
/// wait: a window without a frame must not hold up the others.
fn draw(renderer: &mut GlassRenderer, clock: &mut EffectClock) -> Result<bool, CaptureError> {
    renderer.set_effect_clock(*clock);
    let drawn = renderer.render_frame(Some(Duration::ZERO));
    *clock = renderer.effect_clock();
    drawn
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

/// The one way to build a window's renderer, so that none starts without its liquid values,
/// lenses, effects or adapted look. Over `source` if the window has one, else over the screen.
/// When that fails for good, `fallback` becomes the window's source.
fn attach_renderer(
    hwnd: Hwnd,
    options: GlassOptions,
    (liquid, effects): (LiquidParams, GlassEffects),
    looks: &Looks,
    source: &mut Option<Picture>,
    fallback: Option<BackdropImage>,
    lenses: &[Option<LensSpec>; MAX_LENSES],
) -> Result<GlassRenderer, CaptureError> {
    #[cfg(test)]
    if let Some(err) = selfcheck_retry_attach::refuse(hwnd) {
        return Err(err);
    }
    #[cfg(test)]
    if let Some(err) = selfcheck_retry_status::refuse(hwnd) {
        return Err(err);
    }
    #[cfg(test)]
    if let Some(err) = selfcheck_retry_shown::refuse(hwnd) {
        return Err(err);
    }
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
    renderer.set_effects(looks.effects(effects));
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
            let (liquid, effects, effect_clock, sense) =
                windows.remove(&hwnd).map_or_else(Default::default, |w| {
                    (w.liquid, w.effects, w.effect_clock, w.sense)
                });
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
                        sense,
                        effect_clock,
                        source,
                        lenses: [None; MAX_LENSES],
                        tracker: BackdropTracker::default(),
                        monitor: MonitorTracker::new(query_window_monitor(hwnd)),
                        recovery: RecoveryBackoff::default(),
                        next_recovery_at: Some(Instant::now()),
                        waiting_since: None,
                        status: WindowStatus::Paused(vis),
                        failed_as: WindowStatus::Recovering,
                        had_glass: false,
                        last_render: Instant::now() - Duration::from_secs(1),
                        frame_counter: 0,
                        settled: true,
                        last_pacing: None,
                        was_rendered: false,
                        #[cfg(test)]
                        sent: Vec::new(),
                        #[cfg(test)]
                        sent_effects: Vec::new(),
                    },
                );
                return true;
            }
            let fallback = fallback_image(shared);
            match attach_renderer(
                hwnd,
                options,
                (liquid, effects),
                looks,
                &mut source,
                fallback,
                &[None; MAX_LENSES],
            ) {
                Ok(renderer) => {
                    windows.insert(
                        hwnd,
                        ManagedWindow {
                            renderer: Some(renderer),
                            options,
                            liquid,
                            effects,
                            sense,
                            effect_clock,
                            source,
                            lenses: [None; MAX_LENSES],
                            tracker: BackdropTracker::default(),
                            monitor: MonitorTracker::new(query_window_monitor(hwnd)),
                            recovery: RecoveryBackoff::default(),
                            next_recovery_at: None,
                            waiting_since: None,
                            status: WindowStatus::Running,
                            failed_as: WindowStatus::Recovering,
                            had_glass: true,
                            last_render: Instant::now() - Duration::from_secs(1),
                            frame_counter: 0,
                            settled: true,
                            last_pacing: None,
                            was_rendered: true,
                            #[cfg(test)]
                            sent: Vec::new(),
                            #[cfg(test)]
                            sent_effects: Vec::new(),
                        },
                    );
                }
                Err(err) => {
                    log::warn!("vitrum attach failed for {hwnd:?}: {err}");
                    if inspect_window_visibility(hwnd)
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
                                sense,
                                effect_clock,
                                source,
                                lenses: [None; MAX_LENSES],
                                tracker: BackdropTracker::default(),
                                monitor: MonitorTracker::new(query_window_monitor(hwnd)),
                                recovery,
                                next_recovery_at: Some(Instant::now() + delay),
                                waiting_since: None,
                                status: failed_status(&err),
                                failed_as: failed_status(&err),
                                had_glass: false,
                                last_render: Instant::now() - Duration::from_secs(1),
                                frame_counter: 0,
                                settled: true,
                                last_pacing: None,
                                was_rendered: false,
                                #[cfg(test)]
                                sent: Vec::new(),
                                #[cfg(test)]
                                sent_effects: Vec::new(),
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
                snap.events.remove(&hwnd);
                snap.grids.remove(&hwnd);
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
        EngineCmd::SetEffects { hwnd, effects } => {
            if let Some(win) = windows.get_mut(&hwnd) {
                win.effects = effects;
                send_effects(win, looks);
            }
            true
        }
        EngineCmd::SetWatch { hwnd, id, watch } => {
            if let Some(win) = windows.get_mut(&hwnd) {
                let kept = win.sense.keep_watch(id, watch);
                if let Some(renderer) = win.renderer.as_mut().filter(|_| kept) {
                    renderer.set_watch(id, watch);
                }
            }
            true
        }
        EngineCmd::SetCalm { hwnd, calm } => {
            if let Some(win) = windows.get_mut(&hwnd) {
                win.sense.calm = calm;
                if let Some(renderer) = win.renderer.as_mut() {
                    renderer.set_calm(calm);
                }
            }
            true
        }
        EngineCmd::SetGrid { hwnd, on } => {
            if let Some(win) = windows.get_mut(&hwnd) {
                win.sense.grid = on;
                if let Some(renderer) = win.renderer.as_mut() {
                    renderer.set_grid(on);
                }
                if !on && let Ok(mut snap) = shared.write() {
                    snap.grids.remove(&hwnd);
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
    // Springs move only when drawn, so a paused window's movement cannot end.
    let any_anim = transitioning
        || windows.values().any(|w| {
            !matches!(w.status, WindowStatus::Paused(_))
                && w.renderer.as_ref().is_some_and(GlassRenderer::is_animating)
        });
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
        snap.events.retain(|k, _| windows.contains_key(k));
        snap.grids.retain(|k, _| windows.contains_key(k));
        for (&hwnd, win) in windows {
            snap.statuses.insert(hwnd, win.status);
            snap.readings.insert(hwnd, win.tracker.reading());
        }
    }
}

#[cfg(test)]
#[path = "tests/engine_window.rs"]
mod engine_window;

#[cfg(test)]
#[path = "tests/selfcheck_follow_prefs.rs"]
mod selfcheck_follow_prefs;

#[cfg(test)]
#[path = "selfcheck_last_reading.rs"]
mod selfcheck_last_reading;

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
#[path = "tests/engine.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/selfcheck_first_frame.rs"]
mod selfcheck_first_frame;

#[cfg(test)]
#[path = "tests/selfcheck_keep_lenses.rs"]
mod selfcheck_keep_lenses;

#[cfg(test)]
#[path = "tests/selfcheck_retry_attach.rs"]
mod selfcheck_retry_attach;

#[cfg(test)]
#[path = "tests/selfcheck_retry_status.rs"]
mod selfcheck_retry_status;

#[cfg(test)]
#[path = "tests/selfcheck_retry_shown.rs"]
mod selfcheck_retry_shown;

#[cfg(test)]
#[path = "tests/selfcheck_still_effects.rs"]
mod selfcheck_still_effects;

#[cfg(test)]
#[path = "tests/selfcheck_engine_sense.rs"]
mod selfcheck_engine_sense;

#[cfg(test)]
#[path = "tests/selfcheck_effect_clock_kept.rs"]
mod selfcheck_effect_clock_kept;

#[cfg(test)]
#[path = "tests/selfcheck_reading_settles.rs"]
mod selfcheck_reading_settles;

#[cfg(test)]
#[path = "tests/selfcheck_tone_after_solid.rs"]
mod selfcheck_tone_after_solid;

#[cfg(test)]
#[path = "tests/selfcheck_hidden_rest.rs"]
mod selfcheck_hidden_rest;
