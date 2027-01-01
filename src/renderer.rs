//! End-to-end single-window glass renderer: WGC capture -> Dual-Kawase blur -> Vitrum glass
//! pixel shader -> lower-target DirectComposition swap chain.

use std::ffi::c_void;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_SHADER_RESOURCE, D3D11_BOX, D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT, ID3D11Device,
    ID3D11DeviceContext, ID3D11ShaderResourceView, ID3D11Texture2D,
};
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::UI::WindowsAndMessaging::{GetClientRect, GetWindowRect};

use crate::blur::BlurPyramid;
use crate::calm::{CalmParams, CalmPass};
use crate::d3d::SrvCache;
use crate::dcomp::DirectCompPresenter;
use crate::dirty::{DEFAULT_BLUR_HALO_PX, dirty_regions_intersect_window, union_window_dirty_rect};
use crate::effects::{EffectClock, GlassEffects, GpuEffects};
use crate::frame_bounds::visible_window_bounds;
use crate::glass_shader::{GlassConstants, GlassPipeline};
use crate::gpu_timer::GpuTimer;
use crate::lens::{LensBank, LensSpec};
use crate::liquid::{GpuLiquid, LiquidParams};
use crate::look::{GlassPreset, LookParams};
use crate::presenter::window_uv_rect;
use crate::quality::{QualityTier, scaled_blur_dimensions};
use crate::sensor::{BackdropEvent, Changed, Watch, WatchId, WatchRect, WatchState};
use crate::shape::{DropShadow, GlassShape};
use crate::spring::Spring1D;
use crate::types::{
    CaptureConfig, CaptureError, CaptureMode, Hwnd, ScreenRect, TextureRegion,
    crop_screen_rect_to_texture,
};
use crate::wgc::{CapturedFrame, MonitorCapture};

/// Per-window glass configuration options.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GlassOptions {
    pub look: LookParams,
    pub shape: GlassShape,
    pub shadow: DropShadow,
    /// Interactive cursor specular sheen intensity (`0.0` = disabled, `1.0` = bright).
    pub cursor_sheen: f32,
    /// Blur pyramid resolution and pass-depth tier (`Balanced` by default).
    pub quality: QualityTier,
}

impl Default for GlassOptions {
    fn default() -> Self {
        Self {
            look: LookParams::default(),
            shape: GlassShape::default(),
            shadow: DropShadow::default(),
            cursor_sheen: 0.35,
            quality: QualityTier::default(),
        }
    }
}

/// The window's liquid values with the spring that moves presence, kept apart so
/// tests can drive them without a window.
struct LiquidState {
    params: LiquidParams,
    presence: Spring1D,
}

impl LiquidState {
    fn new() -> Self {
        let params = LiquidParams::default();
        Self {
            params,
            presence: Spring1D::new(params.presence, 18.0),
        }
    }

    /// Returns `true` if anything changed. `snap` skips the spring.
    fn set(&mut self, liquid: LiquidParams, snap: bool) -> bool {
        let liquid = liquid.sanitized();
        if self.params == liquid {
            return false;
        }
        self.params = liquid;
        if snap {
            self.presence.snap(liquid.presence);
        } else {
            self.presence.set_target(liquid.presence);
        }
        true
    }

    /// Faded away and at rest, so nothing on the pane can be seen.
    fn is_gone(&self) -> bool {
        !self.is_animating() && self.presence.value <= 0.0
    }

    fn is_animating(&self) -> bool {
        self.presence.value != self.presence.target || self.presence.velocity != 0.0
    }

    /// Returns `true` if a new frame is due, the one that reaches the target included.
    fn step(&mut self, dt_secs: f32) -> bool {
        let moving = self.is_animating();
        self.presence.step(dt_secs);
        moving
    }

    fn gpu(&self, lenses: &LensBank) -> GpuLiquid {
        // `to_gpu` clamps an overshooting presence.
        LiquidParams {
            presence: self.presence.value,
            ..self.params
        }
        .to_gpu(lenses.packed_mask(self.params.merge_slots))
    }
}

/// The window's effects with their clock and the values the shader buffer
/// holds, kept apart like [`LiquidState`].
struct EffectState {
    effects: GlassEffects,
    clock: EffectClock,
    written: GpuEffects,
}

impl EffectState {
    fn new() -> Self {
        Self {
            effects: GlassEffects::default(),
            clock: EffectClock::default(),
            // A new pipeline's buffer holds the default.
            written: GpuEffects::default(),
        }
    }

    /// Returns `true` if anything changed.
    fn set(&mut self, effects: GlassEffects) -> bool {
        let effects = effects.sanitized();
        let changed = self.effects != effects;
        self.effects = effects;
        changed
    }

    /// Returns `true` if a new picture is due. A glass that is `gone` keeps time
    /// without one.
    fn step(&mut self, dt_secs: f32, gone: bool) -> bool {
        self.clock.step(self.effects, dt_secs) && !gone
    }

    /// The values to write before the next draw, if the buffer holds others.
    fn pending_write(&self) -> Option<GpuEffects> {
        Some(self.clock.gpu(self.effects)).filter(|v| *v != self.written)
    }
}

/// New frames after a present that may carry its echo: a frame already queued
/// can come first.
const ECHO_FRAMES: u8 = 2;

/// Whether `parts`, all inside `target`, leave no pixel of it uncovered.
fn covers(target: TextureRegion, parts: &[TextureRegion]) -> bool {
    // A gap starts at the top of `target` or where a part ends, so only those rows are checked.
    let rows = parts.iter().map(|p| p.y + p.height).chain([target.y]);
    rows.filter(|&y| y < target.y + target.height).all(|y| {
        let mut row: Vec<_> = parts
            .iter()
            .filter(|p| p.y <= y && y < p.y + p.height)
            .collect();
        row.sort_by_key(|p| p.x);
        let reach = row.iter().fold(target.x, |reach, p| {
            if p.x <= reach {
                reach.max(p.x + p.width)
            } else {
                reach
            }
        });
        reach >= target.x + target.width
    })
}

/// A frame's changed areas in window pixels, without those that are the echo of
/// presenting one of the `presented` rectangles (frame pixels). `None`: the
/// frame reports no areas.
///
/// Windows reports a present as a change of exactly that rectangle, or of pieces
/// that make it up when something else changed too.
// shortcut: a real change of exactly such a rectangle looks the same and is
// missed; only Windows could tell the two apart.
fn changed_in_window(
    dirty: Option<&[TextureRegion]>,
    window: ScreenRect,
    monitor: ScreenRect,
    presented: &[TextureRegion],
) -> Option<Vec<WatchRect>> {
    let dirty = dirty?;
    let mut echo = vec![false; dirty.len()];
    for &rect in presented {
        let inside = |a: &TextureRegion| {
            a.x >= rect.x
                && a.y >= rect.y
                && a.x.saturating_add(a.width) <= rect.x + rect.width
                && a.y.saturating_add(a.height) <= rect.y + rect.height
        };
        let pieces: Vec<_> = dirty
            .iter()
            .copied()
            .filter(|a| *a != rect && inside(a))
            .collect();
        // Pieces that do not make it up are changes of their own, also beside the whole.
        let split = covers(rect, &pieces);
        for (echo, a) in echo.iter_mut().zip(dirty) {
            *echo |= *a == rect || split && inside(a);
        }
    }
    let left = window.left.saturating_sub(monitor.left);
    let top = window.top.saturating_sub(monitor.top);
    Some(
        dirty
            .iter()
            .zip(echo)
            .filter(|(_, echo)| !echo)
            .map(|(a, _)| WatchRect {
                x: (i64::from(a.x) - i64::from(left)) as f32,
                y: (i64::from(a.y) - i64::from(top)) as f32,
                width: a.width as f32,
                height: a.height as f32,
            })
            .collect(),
    )
}

/// The presents whose echo is still to come, in screen pixels.
struct Echo {
    glass: ScreenRect,
    partial: Option<ScreenRect>,
    frames_left: u8,
}

impl Echo {
    /// A present of the glass at `window`; `partial` is in window pixels.
    fn of(window: ScreenRect, partial: Option<ScreenRect>) -> Self {
        let partial = partial.map(|r| ScreenRect {
            left: r.left.saturating_add(window.left),
            top: r.top.saturating_add(window.top),
            right: r.right.saturating_add(window.left),
            bottom: r.bottom.saturating_add(window.top),
        });
        Self {
            glass: window,
            partial,
            frames_left: ECHO_FRAMES,
        }
    }

    /// The presented rectangles, in frame pixels, that the frame just arrived may repeat.
    fn take(echo: &mut Option<Self>, monitor: ScreenRect, size: (u32, u32)) -> Vec<TextureRegion> {
        let Some(echo) = echo.as_mut().filter(|echo| echo.frames_left > 0) else {
            return Vec::new();
        };
        echo.frames_left -= 1;
        [Some(echo.glass), echo.partial]
            .into_iter()
            .flatten()
            .filter_map(|rect| crop_screen_rect_to_texture(rect, monitor, size.0, size.1))
            .collect()
    }
}

/// The window's watches with what is needed to feed them from captured frames,
/// kept apart like [`LiquidState`].
#[derive(Default)]
struct WatchFeed {
    state: WatchState,
    /// The window rect of the last note; `None` makes the next one count everything.
    noted: Option<ScreenRect>,
    echo: Option<Echo>,
    paused: bool,
}

impl WatchFeed {
    /// Takes in the window rect and, if a new frame arrived, its changed areas,
    /// monitor rect and size.
    fn note(
        &mut self,
        now: Instant,
        window: ScreenRect,
        frame: Option<(Option<&[TextureRegion]>, ScreenRect, (u32, u32))>,
    ) {
        self.paused = false;
        if self.state.is_empty() {
            return;
        }
        let moved = self.noted != Some(window);
        self.noted = Some(window);
        let areas = frame.and_then(|(dirty, monitor, size)| {
            let presented = Echo::take(&mut self.echo, monitor, size);
            changed_in_window(dirty, window, monitor, &presented)
        });
        let changed = match &areas {
            _ if moved => Changed::Everything,
            Some(areas) => Changed::Areas(areas),
            // A frame without areas, or no frame at all.
            None if frame.is_some() => Changed::Everything,
            None => return,
        };
        self.state
            .note(now, (window.width(), window.height()), changed);
    }

    /// Remembers a present of the glass at `window`; `partial` is in window pixels.
    fn presented(&mut self, window: ScreenRect, partial: Option<ScreenRect>) {
        if self.state.is_empty() {
            return;
        }
        self.echo = Some(Echo::of(window, partial));
    }

    /// The window is no longer looked at: say nothing until the next note, which
    /// counts everything.
    fn pause(&mut self) {
        self.paused = true;
        self.noted = None;
        self.echo = None;
    }

    fn poll(&mut self, now: Instant) -> Vec<BackdropEvent> {
        if self.paused {
            return Vec::new();
        }
        self.state.poll(now)
    }
}

/// What a calm history shows: window rect, monitor rect, frame size and whether it is blurred.
type CalmPlace = (ScreenRect, ScreenRect, (u32, u32), bool);

/// The window's calm glass without its GPU parts, kept apart like [`LiquidState`].
#[derive(Default)]
struct CalmState {
    params: CalmParams,
    place: Option<CalmPlace>,
    /// Passes and offset of the blur the history last moved towards.
    blur: (usize, f32),
    last_run: Option<Instant>,
    echo: Option<Echo>,
}

impl CalmState {
    /// Returns `true` if anything changed.
    fn set(&mut self, params: CalmParams) -> bool {
        // By bits, so that a NaN given twice is no change.
        let bits = |p: CalmParams| (p.seconds.to_bits(), p.hold);
        if bits(self.params) == bits(params) {
            return false;
        }
        if !params.is_on() {
            *self = Self::default();
        }
        self.params = params;
        true
    }

    /// Returns `true` if the history belongs to another place and has to go. A moved window
    /// counts: the history is as large as the window and would smear along.
    fn moved(&mut self, place: CalmPlace) -> bool {
        self.place.replace(place) != Some(place)
    }

    /// Seconds to move the history by. At rest it equals the backdrop, so the time since
    /// then must not count towards the next change.
    fn dt(&mut self, now: Instant, settling: bool) -> f32 {
        let last = self.last_run.replace(now);
        last.filter(|_| settling).map_or(0.0, |last| {
            now.saturating_duration_since(last).as_secs_f32()
        })
    }

    /// Whether a new frame changed something behind the window. Our own present does not:
    /// it would start the following anew for ever.
    fn changed(
        &mut self,
        dirty: Option<&[TextureRegion]>,
        window: ScreenRect,
        monitor: ScreenRect,
        size: (u32, u32),
    ) -> bool {
        let presented = Echo::take(&mut self.echo, monitor, size);
        let halo = DEFAULT_BLUR_HALO_PX as f32;
        let (width, height) = (window.width() as f32, window.height() as f32);
        changed_in_window(dirty, window, monitor, &presented).is_none_or(|areas| {
            areas.iter().any(|a| {
                a.x < width + halo
                    && a.x + a.width > -halo
                    && a.y < height + halo
                    && a.y + a.height > -halo
            })
        })
    }

    fn presented(&mut self, window: ScreenRect) {
        if self.params.is_on() {
            self.echo = Some(Echo::of(window, None));
        }
    }
}

/// The GPU parts of calm glass, made on the first calm draw.
struct CalmGpu {
    pass: CalmPass,
    /// The window's part of the captured frame, for a look without blur.
    part: Option<((u32, u32), ID3D11Texture2D, ID3D11ShaderResourceView)>,
    #[cfg(test)]
    shown: Option<ID3D11ShaderResourceView>,
}

impl CalmGpu {
    fn new(device: &ID3D11Device) -> Result<Self, CaptureError> {
        Ok(Self {
            pass: CalmPass::new(device)?,
            part: None,
            #[cfg(test)]
            shown: None,
        })
    }

    /// Copies `region` of `source` into a texture of its own.
    fn copy_part(
        &mut self,
        device: &ID3D11Device,
        context: &ID3D11DeviceContext,
        source: &ID3D11Texture2D,
        region: TextureRegion,
    ) -> Result<(ID3D11ShaderResourceView, (u32, u32)), CaptureError> {
        let size = (region.width, region.height);
        if self.part.as_ref().is_none_or(|(held, ..)| *held != size) {
            let mut desc = D3D11_TEXTURE2D_DESC::default();
            // SAFETY: `source` is a live texture.
            unsafe { source.GetDesc(&mut desc) };
            (desc.Width, desc.Height) = size;
            desc.Usage = D3D11_USAGE_DEFAULT;
            desc.BindFlags = D3D11_BIND_SHADER_RESOURCE.0 as u32;
            desc.CPUAccessFlags = 0;
            desc.MiscFlags = 0;
            let mut texture = None;
            // SAFETY: the captured frame's descriptor, resized, as a plain shader resource.
            unsafe { device.CreateTexture2D(&desc, None, Some(&mut texture)) }
                .map_err(|e| CaptureError::win("CreateTexture2D(calm part)", e))?;
            let texture = texture.ok_or(CaptureError::Unsupported("calm part null"))?;
            let mut view = None;
            // SAFETY: `texture` has `D3D11_BIND_SHADER_RESOURCE`.
            unsafe { device.CreateShaderResourceView(&texture, None, Some(&mut view)) }
                .map_err(|e| CaptureError::win("CreateShaderResourceView(calm part)", e))?;
            let view = view.ok_or(CaptureError::Unsupported("calm part view null"))?;
            self.part = Some((size, texture, view));
        }
        let (_, texture, view) = self
            .part
            .as_ref()
            .ok_or(CaptureError::Unsupported("calm part missing"))?;
        let area = D3D11_BOX {
            left: region.x,
            top: region.y,
            front: 0,
            right: region.x + region.width,
            bottom: region.y + region.height,
            back: 1,
        };
        // SAFETY: both textures are on this device with one format; `region` lies inside
        // `source` and has the size of `texture`.
        unsafe {
            context.CopySubresourceRegion(texture, 0, 0, 0, 0, source, 0, Some(&area));
        }
        Ok((view.clone(), size))
    }
}

/// Renders live liquid and frosted glass behind a single Win32 `HWND`.
pub struct GlassRenderer {
    hwnd: Hwnd,
    capture: MonitorCapture,
    blur: BlurPyramid,
    glass: GlassPipeline,
    dcomp: DirectCompPresenter,
    gpu_timer: GpuTimer,
    srv_cache: SrvCache,
    options: GlassOptions,
    lenses: LensBank,
    liquid: LiquidState,
    effects: EffectState,
    watches: WatchFeed,
    calm: CalmState,
    calm_gpu: Option<CalmGpu>,
    backdrop_luma: f32,
    cursor_px: Option<[f32; 2]>,
    last_frame: Option<CapturedFrame>,
    last_window_rect: Option<ScreenRect>,
    has_rendered_once: bool,
    dirty: bool,
    started_at: Instant,
    last_tick: Instant,
}

impl GlassRenderer {
    /// Attaches a full liquid/frosted glass pipeline to `hwnd`'s lower DirectComposition target.
    pub fn attach(
        hwnd: Hwnd,
        mut capture_config: CaptureConfig,
        options: GlassOptions,
    ) -> Result<Self, CaptureError> {
        if !capture_config.excluded_windows.contains(&hwnd) {
            capture_config.excluded_windows.push(hwnd);
        }
        let win_rect = query_client_screen_rect(hwnd)?;
        let capture = MonitorCapture::start_for_window(Some(hwnd), capture_config)?;
        let device = capture.device();
        let dcomp = DirectCompPresenter::new(device, hwnd, win_rect.width(), win_rect.height())?;
        let gpu_timer = GpuTimer::new(device)?;
        let blur = BlurPyramid::new(device)?;
        let glass = GlassPipeline::new(device)?;
        let now = Instant::now();

        Ok(Self {
            hwnd,
            capture,
            blur,
            glass,
            dcomp,
            gpu_timer,
            srv_cache: SrvCache::new(6),
            options,
            lenses: LensBank::new(),
            liquid: LiquidState::new(),
            effects: EffectState::new(),
            watches: WatchFeed::default(),
            calm: CalmState::default(),
            calm_gpu: None,
            backdrop_luma: 0.5,
            cursor_px: None,
            last_frame: None,
            last_window_rect: None,
            has_rendered_once: false,
            dirty: true,
            started_at: now,
            last_tick: now,
        })
    }

    /// Returns the active capture exclusion mode.
    #[must_use]
    pub fn mode(&self) -> CaptureMode {
        self.capture.mode()
    }

    /// Updates optical look parameters.
    pub fn set_look(&mut self, look: LookParams) {
        if self.options.look != look {
            self.options.look = look;
            self.dirty = true;
        }
    }

    /// Applies a curated [`GlassPreset`].
    pub fn set_preset(&mut self, preset: GlassPreset) {
        self.set_look(LookParams::from_preset(preset));
    }

    /// Updates full [`GlassOptions`] (look, shape, shadow, cursor sheen).
    pub fn set_options(&mut self, options: GlassOptions) {
        if self.options != options {
            self.options = options;
            self.dirty = true;
        }
    }

    /// Sets the window's liquid values. Presence springs to its new value, or
    /// snaps to it while no frame has been drawn yet.
    pub fn set_liquid(&mut self, liquid: LiquidParams) {
        if self.liquid.set(liquid, !self.has_rendered_once) {
            self.dirty = true;
        }
    }

    /// Sets the window's effects. Moving ones redraw at their own slow pace.
    pub fn set_effects(&mut self, effects: GlassEffects) {
        if self.effects.set(effects) {
            self.dirty = true;
        }
    }

    /// Lets the glass follow its backdrop slowly, or hold it.
    pub fn set_calm(&mut self, calm: CalmParams) {
        if self.calm.set(calm) {
            if !calm.is_on() {
                self.calm_gpu = None;
            }
            self.dirty = true;
        }
    }

    /// Adds, replaces or (with `None`) removes a watch on what lies behind the
    /// window. Returns `false` if it is one too many.
    pub fn set_watch(&mut self, id: WatchId, watch: Option<Watch>) -> bool {
        self.watches.state.set(id, watch, Instant::now())
    }

    /// The watch events due now; `Still` needs no new frame.
    pub fn take_backdrop_events(&mut self) -> Vec<BackdropEvent> {
        self.watches.poll(Instant::now())
    }

    /// To call when the window stops being drawn: the watches report nothing until
    /// the next [`Self::render_frame`], which counts as a change everywhere.
    pub fn pause_watches(&mut self) {
        self.watches.pause();
    }

    /// Sets or fades out a dynamic refractive lens (`slot` in `0..MAX_LENSES`).
    pub fn set_lens(&mut self, slot: usize, spec: Option<LensSpec>) {
        self.lenses.set(slot, spec);
        self.dirty = true;
    }

    /// Snaps a dynamic refractive lens (`slot` in `0..MAX_LENSES`) immediately without spring lag.
    pub fn set_lens_snapped(&mut self, slot: usize, spec: Option<LensSpec>) {
        self.lenses.set_snapped(slot, spec);
        self.dirty = true;
    }

    /// Updates window-local cursor coordinates (in physical pixels) for interactive rim sheen.
    pub fn set_cursor(&mut self, cursor_px: Option<[f32; 2]>) {
        if self.cursor_px != cursor_px {
            self.cursor_px = cursor_px;
            self.dirty = true;
        }
    }

    /// Updates the estimated backdrop luminance (`0.0..=1.0`) used by `ToneMode::Auto`.
    pub fn set_backdrop_luma(&mut self, luma: f32) {
        if luma.is_finite() {
            let clamped = luma.clamp(0.0, 1.0);
            if (self.backdrop_luma - clamped).abs() > 0.005 {
                self.backdrop_luma = clamped;
                self.dirty = true;
            }
        }
    }

    /// Returns `true` if a lens spring or the presence spring is in motion.
    #[must_use]
    pub fn is_animating(&self) -> bool {
        self.lenses.is_animating() || self.liquid.is_animating()
    }

    /// Returns `true` if the underlying WGC capture item was closed by a display power-off or sleep event.
    #[must_use]
    pub fn is_capture_closed(&self) -> bool {
        self.capture.is_closed()
    }

    /// Re-applies the window exclusion handle on the active WGC capture session.
    ///
    /// Windows 11 `SetWindowExclusionList` ignores windows that were hidden or cloaked when registered.
    pub fn sync_exclusions(&mut self) -> Result<(), CaptureError> {
        self.capture.set_excluded_windows(&[self.hwnd])
    }

    /// Requests a minimum WGC capture interval (`IGraphicsCaptureSession5`).
    pub fn set_min_update_interval(&self, interval: Duration) -> bool {
        self.capture.set_min_update_interval(interval)
    }

    /// Releases temporary DXGI driver-managed GPU allocations while idle.
    pub fn trim_vram(&self) {
        crate::d3d::trim_vram(self.capture.device());
    }

    /// Returns the most recently measured pure GPU shader execution time in microseconds.
    #[must_use]
    pub fn last_gpu_us(&self) -> Option<f64> {
        self.gpu_timer.last_gpu_us()
    }

    /// Polls any completed hardware GPU timestamp query without stalling the CPU.
    pub fn poll_gpu_us(&mut self) -> Option<f64> {
        self.gpu_timer.try_poll(self.capture.context())
    }

    /// Reads back a tiny 4x4 (64-byte) sample from the deepest blur mip (or captured frame)
    /// for ultra-fast backdrop luminance and dominant-color estimation.
    pub fn sample_tiny_backdrop_bgra(&self) -> Option<Vec<u8>> {
        let (tex, (w, h)) = if let Some((tex, dim)) = self.blur.smallest_mip() {
            (tex, dim)
        } else {
            let frame = self.last_frame.as_ref()?;
            (frame.texture(), (frame.width(), frame.height()))
        };
        let sw = w.clamp(1, 4);
        let sh = h.clamp(1, 4);
        let region = crate::types::TextureRegion {
            x: (w.saturating_sub(sw)) / 2,
            y: (h.saturating_sub(sh)) / 2,
            width: sw,
            height: sh,
        };
        self.capture.readback_texture_region(tex, region).ok()
    }

    /// Renders one glass frame if a new capture frame arrived, window bounds changed, or
    /// parameters/lenses changed. Returns `Ok(true)` if a frame was presented, `Ok(false)` if
    /// skipped (zero GPU work when idle).
    pub fn render_frame(&mut self, wait_timeout: Option<Duration>) -> Result<bool, CaptureError> {
        let now = Instant::now();
        let dt = now.saturating_duration_since(self.last_tick).as_secs_f32();
        self.last_tick = now;

        let animating = self.lenses.step(dt);
        // Stays set until a frame is drawn, so the settled value is never lost.
        if self.liquid.step(dt) {
            self.dirty = true;
        }
        if self.effects.step(dt, self.liquid.is_gone()) {
            self.dirty = true;
        }
        // Calm follows at the pace of the effects: every tick is due until it has caught up.
        // shortcut: a long calm time redraws each tick until then (30 s: about 3 minutes), also
        // when the pass draws nothing; ask the pass whether a draw is due if that costs too much.
        let settling = self.calm_gpu.as_ref().is_some_and(|c| c.pass.is_settling());
        if settling {
            self.dirty = true;
        }
        let win_rect = query_client_screen_rect(self.hwnd)?;
        let bounds_changed = self.last_window_rect != Some(win_rect);

        let mut got_new_frame = false;
        if let Some(frame) = self.capture.try_latest_frame()? {
            self.last_frame = Some(frame);
            got_new_frame = true;
        } else if self.last_frame.is_none()
            && let Some(timeout) = wait_timeout
        {
            self.last_frame = Some(self.capture.next_frame(timeout)?);
            got_new_frame = true;
        }

        // Before any early return: the watches also work while nothing is drawn.
        let new_frame = self.last_frame.as_ref().filter(|_| got_new_frame);
        self.watches.note(
            Instant::now(),
            win_rect,
            new_frame.map(|f| {
                let size = (f.width(), f.height());
                (f.dirty_regions(), f.monitor_rect(), size)
            }),
        );

        let calm_on = self.calm.params.is_on();
        let changed = calm_on
            && new_frame.is_some_and(|f| {
                let size = (f.width(), f.height());
                self.calm
                    .changed(f.dirty_regions(), win_rect, f.monitor_rect(), size)
            });
        if changed && let Some(calm) = &mut self.calm_gpu {
            calm.pass.note_new_backdrop();
        }

        if !got_new_frame && !bounds_changed && !self.dirty && !animating {
            return Ok(false);
        }

        let Some(frame) = self.last_frame.as_ref() else {
            return Ok(false);
        };

        let static_layout = !bounds_changed && !self.dirty && !animating && self.has_rendered_once;
        // Without a change behind the window, or while held, a new frame changes nothing.
        if calm_on && got_new_frame && static_layout && (!changed || self.calm.params.hold) {
            return Ok(false);
        }
        if got_new_frame
            && static_layout
            && !dirty_regions_intersect_window(
                frame.dirty_regions(),
                win_rect,
                frame.monitor_rect(),
                (frame.width(), frame.height()),
                DEFAULT_BLUR_HALO_PX,
            )
        {
            return Ok(false);
        }
        // A calm picture changes all over, so it is presented whole.
        let present_dirty_rect = if got_new_frame && static_layout && !calm_on {
            union_window_dirty_rect(
                frame.dirty_regions(),
                win_rect,
                frame.monitor_rect(),
                (frame.width(), frame.height()),
                DEFAULT_BLUR_HALO_PX,
            )
        } else {
            None
        };

        let win_w = win_rect.width().max(1);
        let win_h = win_rect.height().max(1);
        let device = self.capture.device().clone();
        let context = self.capture.context().clone();
        self.dcomp.resize(&device, win_w, win_h)?;

        let uv_rect = window_uv_rect(
            win_rect,
            frame.monitor_rect(),
            (frame.width(), frame.height()),
        )
        .ok_or(CaptureError::EmptyRegion)?;

        let sharp_srv = self.srv_cache.get_or_create(&device, frame.texture())?;
        let resolved_look = self.options.look.resolve(self.backdrop_luma);
        let blur_passes = self.options.quality.clamp_passes(resolved_look.blur_passes);
        let blur_base = scaled_blur_dimensions(win_w, win_h, self.options.quality);

        self.gpu_timer.begin(&context);
        let mut blur_size = None;
        let blur_srv = if blur_passes == 0 {
            self.blur.clear_last_depth();
            sharp_srv.clone()
        } else {
            let (srv, _, size) = self.blur.run(
                &device,
                &context,
                &sharp_srv,
                (frame.width(), frame.height()),
                uv_rect,
                blur_base,
                blur_passes,
                resolved_look.blur_offset,
            )?;
            blur_size = Some(size);
            srv.clone()
        };

        // Calm glass reads its history for both pictures. It holds only the window's part,
        // stretched over the window as the live pictures are, so the shader reads all of it.
        let (sharp_srv, blur_srv, uv_rect) = if calm_on {
            let calm = match &mut self.calm_gpu {
                Some(calm) => calm,
                none => none.insert(CalmGpu::new(&device)?),
            };
            let size = (frame.width(), frame.height());
            let place = (win_rect, frame.monitor_rect(), size, blur_size.is_some());
            // Another amount of blur is another picture to follow, also on a still backdrop.
            let blur = (blur_passes, resolved_look.blur_offset);
            if std::mem::replace(&mut self.calm.blur, blur) != blur {
                calm.pass.note_new_backdrop();
            }
            if self.calm.moved(place) {
                calm.pass.reset();
            }
            let (current, size) = match blur_size {
                Some(size) => (blur_srv, size),
                None => {
                    let monitor = frame.monitor_rect();
                    let part = crop_screen_rect_to_texture(win_rect, monitor, size.0, size.1)
                        .ok_or(CaptureError::EmptyRegion)?;
                    calm.copy_part(&device, &context, frame.texture(), part)?
                }
            };
            let dt = self.calm.dt(now, settling);
            let params = self.calm.params;
            let picture = calm
                .pass
                .run(&device, &context, &current, size, params, dt)?;
            #[cfg(test)]
            {
                calm.shown = Some(picture.clone());
            }
            (picture.clone(), picture, [0.0, 0.0, 1.0, 1.0])
        } else {
            (sharp_srv, blur_srv, uv_rect)
        };

        let resolved_shape = self.options.shape.resolve(win_w, win_h);
        let (gpu_lenses, lens_count) = self.lenses.pack_gpu();
        let constants = GlassConstants::build(
            self.dcomp.size(),
            uv_rect,
            resolved_shape,
            self.options.shadow,
            resolved_look,
            gpu_lenses,
            lens_count,
            self.cursor_px,
            self.options.cursor_sheen,
            self.started_at.elapsed().as_secs_f32(),
        )
        .with_surface(self.options.look.surface.to_gpu())
        .with_liquid(self.liquid.gpu(&self.lenses));

        let rtv = self.dcomp.backbuffer_rtv()?;
        self.dcomp.discard_backbuffer(&context);
        if let Some(value) = self.effects.pending_write() {
            self.glass.set_effects(&context, &value)?;
            self.effects.written = value;
        }
        self.glass.draw(
            &context,
            rtv,
            &sharp_srv,
            &blur_srv,
            self.dcomp.size(),
            &constants,
        )?;
        self.gpu_timer.end(&context);
        let _ = self.gpu_timer.try_poll(&context);
        self.dcomp.present_dirty(present_dirty_rect)?;
        self.watches.presented(win_rect, present_dirty_rect);
        self.calm.presented(win_rect);

        self.last_window_rect = Some(win_rect);
        self.has_rendered_once = true;
        self.dirty = false;
        Ok(true)
    }
}

fn client_rect_to_screen_rect(
    origin_x: i32,
    origin_y: i32,
    width: i32,
    height: i32,
) -> Option<ScreenRect> {
    if width <= 0 || height <= 0 {
        return None;
    }
    Some(ScreenRect {
        left: origin_x,
        top: origin_y,
        right: origin_x.saturating_add(width),
        bottom: origin_y.saturating_add(height),
    })
}

fn query_client_screen_rect(hwnd: Hwnd) -> Result<ScreenRect, CaptureError> {
    let raw = HWND(hwnd.0 as *mut c_void);
    let mut client = RECT::default();
    let mut origin = POINT { x: 0, y: 0 };
    // SAFETY: `hwnd` is the attached window handle; both structs are stack-allocated out params.
    let client_ok = unsafe {
        GetClientRect(raw, &mut client).is_ok() && ClientToScreen(raw, &mut origin).as_bool()
    };
    if client_ok
        && let Some(rect) = client_rect_to_screen_rect(
            origin.x,
            origin.y,
            client.right - client.left,
            client.bottom - client.top,
        )
    {
        return Ok(rect);
    }

    if let Ok(ext) = visible_window_bounds(hwnd) {
        return Ok(ext);
    }

    let mut rc = RECT::default();
    // SAFETY: `hwnd` is the attached window handle.
    unsafe { GetWindowRect(raw, &mut rc) }.map_err(|e| CaptureError::win("GetWindowRect", e))?;
    Ok(ScreenRect {
        left: rc.left,
        top: rc.top,
        right: rc.right,
        bottom: rc.bottom,
    })
}

#[cfg(test)]
#[path = "tests/selfcheck_liquid_state.rs"]
mod selfcheck_liquid_state;

#[cfg(test)]
#[path = "tests/selfcheck_effect_state.rs"]
mod selfcheck_effect_state;

#[cfg(test)]
#[path = "tests/selfcheck_watch_feed.rs"]
mod selfcheck_watch_feed;

#[cfg(test)]
#[path = "tests/selfcheck_calm_renderer.rs"]
mod selfcheck_calm_renderer;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glass_options_defaults_to_liquid_preset_with_cursor_sheen() {
        let opts = GlassOptions::default();
        assert_eq!(opts.look, LookParams::from_preset(GlassPreset::Liquid));
        assert!(opts.cursor_sheen > 0.0 && opts.cursor_sheen <= 1.0);
    }

    #[test]
    fn client_rect_to_screen_rect_handles_negative_origins_and_empty_bounds() {
        assert_eq!(client_rect_to_screen_rect(100, 200, 0, 500), None);
        assert_eq!(client_rect_to_screen_rect(100, 200, 500, -1), None);
        let rect = client_rect_to_screen_rect(-1920, -24, 1280, 720).expect("valid client rect");
        assert_eq!(rect.left, -1920);
        assert_eq!(rect.top, -24);
        assert_eq!(rect.right, -640);
        assert_eq!(rect.bottom, 696);
        assert_eq!(rect.width(), 1280);
        assert_eq!(rect.height(), 720);
    }
}
